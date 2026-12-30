import assert from "node:assert/strict";
import { once } from "node:events";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { createServer } from "node:http";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { exportJWK, generateKeyPair, SignJWT } from "jose";
import { createHandler } from "./server.mjs";

async function verifySignIn(t, clientSecret) {
  const root = await mkdtemp(join(tmpdir(), "starboard-"));
  t.after(() => rm(root, { recursive: true, force: true }));
  await writeFile(join(root, "index.html"), "<p>Private board</p>");
  await writeFile(join(root, "feed.json"), '["private post"]');
  const boards = [
    { id: 1, name: "Starboard", emojis: ["⭐"], posts: ["starred post"] },
    { id: 2, name: "Fireboard", emojis: ["123456789012345678"], posts: ["upvoted post"] },
  ];
  await writeFile(join(root, "boards.json"), JSON.stringify(boards));
  const origin = "https://starboard.example";
  const issuer = "https://id.purduehackers.com/api/auth";
  const clientId = "starboard";
  const { privateKey, publicKey } = await generateKeyPair("EdDSA", { extractable: true });
  const jwk = await exportJWK(publicKey);
  const realFetch = globalThis.fetch;
  let nonce;
  let challenge;
  let exchanges = 0;

  t.mock.method(globalThis, "fetch", async (input, options) => {
    switch (String(input)) {
      case `${issuer}/.well-known/openid-configuration`:
        return Response.json({
          issuer,
          authorization_endpoint: `${issuer}/authorize`,
          token_endpoint: `${issuer}/token`,
          jwks_uri: `${issuer}/jwks`,
          id_token_signing_alg_values_supported: ["EdDSA"],
          authorization_response_iss_parameter_supported: true,
        });
      case `${issuer}/jwks`:
        return Response.json({ keys: [{ ...jwk, kid: "test", alg: "EdDSA" }] });
      case `${issuer}/token`: {
        exchanges++;
        const body = options.body;
        assert.equal(body.get("redirect_uri"), `${origin}/callback`);
        const authorization = new Headers(options.headers).get("authorization");
        if (clientSecret) {
          assert.match(authorization, /^Basic /);
          const credentials = Buffer.from(authorization.slice(6), "base64").toString();
          assert.deepEqual(credentials.split(":").map(decodeURIComponent), [clientId, clientSecret]);
        } else {
          assert.equal(authorization, null);
          assert.equal(body.get("client_id"), clientId);
        }
        const digest = await crypto.subtle.digest(
          "SHA-256", new TextEncoder().encode(body.get("code_verifier")),
        );
        assert.equal(Buffer.from(digest).toString("base64url"), challenge);
        const token = await new SignJWT({ nonce })
          .setProtectedHeader({ alg: "EdDSA", kid: "test" })
          .setIssuer(issuer)
          .setAudience(clientId)
          .setSubject("new-purdue-hackers-account")
          .setIssuedAt()
          .setExpirationTime("2m")
          .sign(privateKey);
        return Response.json({ access_token: "access", token_type: "Bearer", id_token: token });
      }
      default:
        throw new Error("Unexpected request to mock issuer");
    }
  });

  const server = createServer(createHandler({
    STARBOARD_ORIGIN: origin,
    PH_ID_CLIENT_ID: clientId,
    PH_ID_CLIENT_SECRET: clientSecret,
    STARBOARD_SESSION_SECRET: "aa".repeat(32),
    STARBOARD_WWW: root,
  }));
  server.listen(0, "127.0.0.1");
  t.after(() => server.close());
  await once(server, "listening");
  const request = (path, options) => realFetch(`http://127.0.0.1:${server.address().port}${path}`, {
    redirect: "manual", ...options,
  });
  const anonymous = await request("/");
  assert.match(await anonymous.text(), /Sign in with Purdue Hackers ID/);
  assert.equal(anonymous.headers.get("referrer-policy"), "no-referrer");
  assert.match(await (await request("/index.html")).text(), /Sign in with Purdue Hackers ID/);
  const feed = await request("/feed.json");
  assert.equal(feed.status, 401);
  assert.equal(await feed.text(), "");
  assert.match(feed.headers.get("cache-control"), /no-store/);
  const trailingSlash = await request("/starboard/");
  assert.equal(trailingSlash.status, 303);
  assert.equal(trailingSlash.headers.get("location"), "/starboard");
  assert.match(await (await request("/starboard")).text(), /href="\/login\?board=\/starboard"/);
  assert.match(await (await request("/fireboard")).text(), /href="\/login\?board=\/fireboard"/);
  assert.equal((await request("/boards.json?board=/fireboard")).status, 401);
  const boardFeed = await request("/boards.json");
  assert.equal(boardFeed.status, 401);
  assert.equal(await boardFeed.text(), "");
  assert.equal((await request("/.feed.tmp")).status, 404);
  assert.equal((await request("/callback?code=code&state=unsolicited")).status, 400);

  async function login(query = "") {
    const response = await request("/login" + query);
    assert.equal(response.status, 303);
    const params = new URL(response.headers.get("location")).searchParams;
    assert.equal(params.get("scope"), "openid");
    assert.equal(params.get("redirect_uri"), `${origin}/callback`);
    nonce = params.get("nonce");
    challenge = params.get("code_challenge");
    const stored = response.headers.getSetCookie()[0];
    assert.match(stored, /Secure; HttpOnly; SameSite=Lax/);
    return { state: params.get("state"), cookie: stored.split(";")[0] };
  }

  let flow = await login();
  const callback = (state, cookie) => request(`/callback?${new URLSearchParams({
    code: "code", state, iss: issuer,
  })}`, { headers: { cookie } });
  assert.equal((await callback("wrong", flow.cookie)).status, 400);
  assert.equal(exchanges, 0);
  nonce = "wrong-nonce";
  const denied = await callback(flow.state, flow.cookie);
  assert.equal(denied.status, 400);
  assert.equal(exchanges, 1);
  assert.doesNotMatch(denied.headers.get("set-cookie"), /starboard-session/);

  flow = await login(clientSecret ? "?board=//example.org" : "?board=/fireboard");
  const accepted = await callback(flow.state, flow.cookie);
  assert.equal(accepted.status, 303);
  assert.equal(accepted.headers.get("location"), clientSecret ? "/" : "/fireboard");
  const session = accepted.headers.getSetCookie().find(value => value.startsWith("__Host-starboard-session="));
  assert.match(session, /Secure; HttpOnly; SameSite=Lax/);
  const headers = { cookie: session.split(";")[0] };
  const page = await request("/index.html", { headers });
  assert.equal(await page.text(), "<p>Private board</p>");
  assert.equal(page.headers.get("referrer-policy"), "same-origin");
  assert.equal(await (await request("/fireboard", { headers })).text(), "<p>Private board</p>");
  const view = async path => (await request("/boards.json?board=" + path, { headers })).json();
  assert.deepEqual(await view("/fireboard"), [
    { id: 1, name: "Starboard", path: "/starboard" },
    { ...boards[1], path: "/fireboard" },
  ]);
  assert.deepEqual(await view("/"), await view("/starboard"));
  assert.deepEqual((await view("/"))[0].posts, boards[0].posts);
  assert.ok((await view("/gone")).every(board => !board.posts));
  assert.deepEqual(await (await request("/feed.json", { headers })).json(), ["private post"]);
  assert.deepEqual(await (await request("/boards.json", { headers })).json(), boards);
  assert.equal((await request("/feed.json", { headers: { cookie: headers.cookie + "invalid" } })).status, 401);
  assert.equal((await request("/logout", { method: "POST", headers })).status, 403);
  const names = ["Fire Board", "Fire-Board", "login", "🔥", "board-1", "Top Stars"];
  await writeFile(join(root, "boards.json"), JSON.stringify(names.map((name, id) => ({ id, name, posts: [] }))));
  assert.deepEqual((await view("/")).map(board => board.path),
    ["/board-0", "/board-1", "/board-2", "/board-3", "/board-4", "/top-stars"]);
  const logout = await request("/logout", { method: "POST", headers: { ...headers, origin } });
  assert.equal(logout.status, 303);
  assert.match(logout.headers.get("set-cookie"), /starboard-session=; Path=\/; Max-Age=0/);
}

test("any authenticated Purdue Hackers ID can access a public client's page and feed", t => verifySignIn(t));
test("confidential clients sign in using HTTP Basic authentication", t => verifySignIn(t, "test-secret"));
