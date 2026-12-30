import { reactionImage } from "./reaction.js";
import { renderMessage } from "./markdown.js";

const feed = document.querySelector("#feed");
const statusLine = document.querySelector("#status");
const notice = statusLine.closest("aside");
const count = document.querySelector("#count");
const template = document.querySelector("#post-template");
const picker = document.querySelector("#board-picker");
const select = document.querySelector("#board");
const boardReactions = document.querySelector("#board-reactions");
let boards = [];
let selectedId = "";
let previous;
let topFirst = false;

// Give each card enough grid rows for its height, including after images load.
const sizes = new ResizeObserver(entries => {
  for (const { target } of entries) {
    target.style.gridRowEnd = `span ${target.offsetHeight + 16}`;
  }
});

function picture(url, className, alt) {
  const img = new Image();
  img.className = className;
  img.alt = alt;
  img.loading = "lazy";
  img.onerror = () => img.remove();
  img.src = url;
  return img;
}

function reaction(emoji) {
  const { src, alt } = reactionImage(emoji);
  const image = picture(src, "", alt);
  if (alt) image.onerror = () => image.replaceWith(alt);
  return image;
}

function card(post, emojis) {
  const element = template.content.firstElementChild.cloneNode(true);
  element.querySelector("strong").textContent = post.author;
  const avatar = element.querySelector(".avatar");
  avatar.textContent = post.author.slice(0, 1).toUpperCase();
  if (post.avatar) {
    const image = picture(post.avatar, "avatar", "");
    image.onerror = () => image.replaceWith(avatar);
    avatar.replaceWith(image);
  }

  const date = new Date(post.time);
  const time = element.querySelector("time");
  time.dateTime = date.toISOString();
  time.title = date.toLocaleString();
  time.textContent = date.toLocaleString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
    hour: "numeric",
    minute: "2-digit",
  });

  const body = element.querySelector(".post-text");
  renderMessage(body, post);
  if (post.image) {
    body.after(picture(post.image, "media", "Image shared by " + post.author));
  }

  const score = element.querySelector(".score");
  score.append(...emojis.map(reaction), String(post.points));
  element.querySelector(".post-meta a").href = post.url;
  return element;
}

function render() {
  const board = boards.find(item => String(item.id) === selectedId);
  const posts = board?.posts ?? [];
  const sorted = topFirst ? [...posts].sort((a, b) => b.points - a.points) : posts;
  boardReactions.replaceChildren(...(board?.emojis ?? []).map(reaction));
  sizes.disconnect();
  feed.replaceChildren(...sorted.map(post => card(post, board.emojis)));
  for (const item of feed.children) sizes.observe(item);
  count.textContent = posts.length + (posts.length === 1 ? " post" : " posts");
  showBoardStatus();
}

function updateBoards(next) {
  if (next[0]?.path) {
    const active = next.find(board => board.posts);
    selectedId = active ? String(active.id) : "";
    if (active && location.pathname !== active.path) history.replaceState(null, "", active.path);
  } else if (!next.some(board => String(board.id) === selectedId)) {
    // Static previews and older servers return posts for every board.
    selectedId = next.length ? String(next[0].id) : "";
  }
  const currentOptions = [...select.options].map(option => [option.value, option.text]);
  const options = next.map(board => [String(board.id), board.name]);
  if (JSON.stringify(options) !== JSON.stringify(currentOptions)) {
    select.replaceChildren(...options.map(([value, label]) => new Option(label, value)));
  }
  select.value = selectedId;
  picker.hidden = !next.length || (next.length === 1 && !!selectedId);
  boards = next;
  render();
}

select.addEventListener("change", () => {
  const board = boards.find(item => String(item.id) === select.value);
  if (board?.path) {
    select.value = selectedId;
    location.assign(board.path);
    return;
  }
  selectedId = select.value;
  render();
});

document.querySelector('[data-ph-toggle="sort"]').addEventListener("ph:change", event => {
  topFirst = event.detail.value === "top";
  if (previous !== undefined) render();
});

function showStatus(message) {
  if (message !== statusLine.textContent) statusLine.textContent = message;
  notice.hidden = !message;
}

function showBoardStatus() {
  const board = boards.find(item => String(item.id) === selectedId);
  if (board?.posts.length) showStatus("");
  else if (board) showStatus("No posts on this board yet.");
  else showStatus(boards.length ? "Board unavailable. Choose another board above." : "No boards are available.");
}

async function update() {
  try {
    const query = new URLSearchParams({ board: location.pathname });
    let response = await fetch(`/boards.json?${query}`, { cache: "no-store" });
    const legacy = response.status === 404;
    if (legacy) response = await fetch("./feed.json", { cache: "no-store" });
    if (response.status === 401) {
      feed.replaceChildren();
      count.textContent = "";
      window.location.reload();
      return;
    }
    if (!response.ok) throw new Error("Feed request failed");

    const data = await response.text();
    if (data !== previous) {
      const parsed = JSON.parse(data);
      updateBoards(legacy ? [{ id: "legacy", name: "Starboard", emojis: ["😭"], posts: parsed }] : parsed);
      previous = data;
    } else {
      showBoardStatus();
    }
  } catch {
    showStatus("Couldn’t refresh posts. Retrying shortly…");
  }
  setTimeout(update, 10000);
}

update();
