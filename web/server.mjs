import { readFile } from "node:fs/promises";
import { createServer } from "node:http";
import { resolve } from "node:path";
import { SignJWT, jwtVerify } from "jose";
import * as oidc from "openid-client";

const issuer = new URL("https://id.purduehackers.com/api/auth");
const flowCookie = "__Host-starboard-login";
const sessionCookie = "__Host-starboard-session";
const flowAge = 600;
const sessionAge = 3600;

const files = new Map([
  ["/", ["index.html", "text/html; charset=utf-8"]],
  ["/index.html", ["index.html", "text/html; charset=utf-8"]],
  ["/feed.json", ["feed.json", "application/json"]],
  ["/boards.json", ["boards.json", "application/json"]],
]);

function isBoardPath(path) {
  return /^\/[a-z0-9]+(?:-[a-z0-9]+)*$/.test(path) && !["/login", "/logout", "/callback"].includes(path);
}

function boardView(boards, requested) {
  const paths = boards.map(({ name }) => "/" + name.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, ""));
  return boards.map(({ id, name, emojis, posts }, index) => {
    let path = paths[index];
    if (!isBoardPath(path) || /^\/board-\d+$/.test(path) || paths.indexOf(path) !== paths.lastIndexOf(path)) {
      path = `/board-${id}`;
    }
    const selected = requested ? path === requested : index === 0;
    return selected ? { id, name, path, emojis, posts } : { id, name, path };
  });
}

function cookie(name, value, age) {
  return `${name}=${value}; Path=/; Max-Age=${age}; Secure; HttpOnly; SameSite=Lax`;
}

function redirect(response, location, cookies = []) {
  response.writeHead(303, { Location: location, "Set-Cookie": cookies });
  response.end();
}

function loginPage(response, status, message, board = "", label = "Sign in with Purdue Hackers ID") {
  response.writeHead(status, { "Content-Type": "text/html; charset=utf-8" });
  response.end(`<!doctype html>
<html lang="en">
<head>
  <meta charset="utf-8">
  <meta name="viewport" content="width=device-width, initial-scale=1">
  <title>Starboard sign-in</title>
  <style>
    body { background: #fffdf6; color: #151515; font: 1.1rem system-ui, sans-serif; margin: 0; }
    main { max-width: 34rem; margin: 16vh auto 0; padding: 1.5rem; }
    h1 { font-size: clamp(2.5rem, 9vw, 4rem); margin: 0; }
    a { display: inline-block; background: #fbdc41; color: inherit; padding: .75rem 1rem; font-weight: 700; }
  </style>
</head>
<body>
  <main>
    <h1>Starboard</h1>
    <p>${message}</p>
    <a href="/login${board ? "?board=" + board : ""}">${label}</a>
  </main>
</body>
</html>`);
}

export function createHandler(env = process.env) {
  const origin = URL.parse(env.STARBOARD_ORIGIN ?? "");
  if (origin?.protocol !== "https:" || origin.origin !== env.STARBOARD_ORIGIN) {
    throw new Error("STARBOARD_ORIGIN must be the public HTTPS origin without a trailing slash");
  }
  const clientId = env.PH_ID_CLIENT_ID?.trim();
  if (!clientId) throw new Error("PH_ID_CLIENT_ID is required");
  if (!/^[0-9a-f]{64}$/i.test(env.STARBOARD_SESSION_SECRET ?? "")) {
    throw new Error("STARBOARD_SESSION_SECRET must contain 32 random bytes in hex");
  }
  const secret = Buffer.from(env.STARBOARD_SESSION_SECRET, "hex");
  const callback = new URL("/callback", origin).href;
  const root = resolve(env.STARBOARD_WWW ?? "../www");
  let configuration;

  function provider() {
    configuration ??= oidc.discovery(
      issuer, clientId, undefined,
      env.PH_ID_CLIENT_SECRET ? oidc.ClientSecretBasic(env.PH_ID_CLIENT_SECRET) : oidc.None(),
      { execute: [oidc.enableNonRepudiationChecks], timeout: 10 },
    ).catch(error => {
      configuration = undefined;
      throw error;
    });
    return configuration;
  }

  function seal(name, claims, age) {
    return new SignJWT(claims)
      .setProtectedHeader({ alg: "HS256", typ: name })
      .setAudience(origin.origin)
      .setExpirationTime(`${age}s`)
      .sign(secret);
  }

  async function unseal(request, name) {
    const pair = request.headers.cookie?.split(/;\s*/).find(value => value.startsWith(`${name}=`));
    if (!pair) return;
    try {
      const { payload } = await jwtVerify(pair.slice(name.length + 1), secret, {
        algorithms: ["HS256"], typ: name, audience: origin.origin, requiredClaims: ["exp"],
      });
      return payload;
    } catch {
      return undefined;
    }
  }

  return async function handle(request, response) {
    response.setHeader("Cache-Control", "private, no-store");
    response.setHeader("Referrer-Policy", "no-referrer");
    response.setHeader("X-Content-Type-Options", "nosniff");
    response.setHeader("X-Frame-Options", "DENY");
    const target = request.url;
    const queryStart = target.indexOf("?");
    const path = queryStart === -1 ? target : target.slice(0, queryStart);
    const requested = queryStart === -1 ? null : new URLSearchParams(target.slice(queryStart)).get("board");
    const board = isBoardPath(requested) ? requested : "";

    if (path === "/logout" && request.method === "POST") {
      if (request.headers.origin !== origin.origin) {
        response.writeHead(403).end();
        return;
      }
      redirect(response, "/", [cookie(sessionCookie, "", 0), cookie(flowCookie, "", 0)]);
      return;
    }
    if (request.method !== "GET" && request.method !== "HEAD") {
      response.writeHead(405, { Allow: path === "/logout" ? "POST" : "GET, HEAD" }).end();
      return;
    }

    try {
      if (path === "/login" && request.method === "GET") {
        const config = await provider();
        const verifier = oidc.randomPKCECodeVerifier();
        const state = oidc.randomState();
        const nonce = oidc.randomNonce();
        const location = oidc.buildAuthorizationUrl(config, {
          redirect_uri: callback,
          scope: "openid",
          state,
          nonce,
          code_challenge: await oidc.calculatePKCECodeChallenge(verifier),
          code_challenge_method: "S256",
        });
        const flow = await seal(flowCookie, { verifier, state, nonce, board }, flowAge);
        redirect(response, location.href, [cookie(flowCookie, flow, flowAge)]);
        return;
      }

      if (path === "/callback" && request.method === "GET") {
        response.setHeader("Set-Cookie", cookie(flowCookie, "", 0));
        const flow = await unseal(request, flowCookie);
        if (!flow) {
          loginPage(response, 400, "Your sign-in attempt expired. Please try again.");
          return;
        }
        const currentUrl = new URL(callback);
        if (queryStart !== -1) currentUrl.search = target.slice(queryStart);
        let subject;
        try {
          const tokens = await oidc.authorizationCodeGrant(await provider(), currentUrl, {
            pkceCodeVerifier: flow.verifier,
            expectedState: flow.state,
            expectedNonce: flow.nonce,
            idTokenExpected: true,
          });
          subject = tokens.claims()?.sub;
          if (!subject) throw new Error("Purdue Hackers ID subject is missing");
        } catch {
          loginPage(response, 400, "Purdue Hackers ID couldn’t complete sign-in. Please try again.", flow.board);
          return;
        }
        const session = await seal(sessionCookie, { sub: subject }, sessionAge);
        redirect(response, flow.board || "/", [cookie(flowCookie, "", 0), cookie(sessionCookie, session, sessionAge)]);
        return;
      }

      if (path.endsWith("/") && isBoardPath(path.slice(0, -1))) {
        redirect(response, path.slice(0, -1));
        return;
      }
      const boardPath = isBoardPath(path) ? path : "";
      const file = files.get(boardPath ? "/" : path);
      if (!file) {
        response.writeHead(404).end();
        return;
      }
      const session = await unseal(request, sessionCookie);
      if (!session?.sub) {
        if (file[1] === "application/json") response.writeHead(401).end();
        else loginPage(response, 200, "Sign in with your Purdue Hackers ID to view Starboard.", boardPath);
        return;
      }

      const [filename, contentType] = file;
      let contents = await readFile(resolve(root, filename));
      if (path === "/boards.json" && requested !== null) {
        contents = Buffer.from(JSON.stringify(boardView(JSON.parse(contents), board)));
      }
      if (filename === "index.html") response.setHeader("Referrer-Policy", "same-origin");
      response.writeHead(200, { "Content-Type": contentType, "Content-Length": contents.length });
      response.end(request.method === "HEAD" ? undefined : contents);
    } catch (error) {
      if (path === "/boards.json" && error.code === "ENOENT") {
        response.writeHead(404).end();
        return;
      }
      // Avoid logging callback URLs, token responses or credentials.
      console.error("Starboard request failed:", error.code ?? error.name);
      loginPage(response, 503, "Starboard is temporarily unavailable. Please try again.", "", "Try signing in");
    }
  };
}

if (import.meta.main) createServer(createHandler()).listen(8080, "0.0.0.0");
