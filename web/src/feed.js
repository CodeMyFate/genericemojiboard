const feed = document.querySelector("#feed");
const statusLine = document.querySelector("#status");
const notice = statusLine.closest("aside");
const count = document.querySelector("#count");
const template = document.querySelector("#post-template");
const picker = document.querySelector("#board-picker");
const select = document.querySelector("#board");
const customEmoji = /^\d{10,20}$/;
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
  time.textContent = date.toLocaleDateString(undefined, {
    month: "short",
    day: "numeric",
    year: "numeric",
  });

  const body = element.querySelector(".post-text");
  let start = 0;
  for (const match of post.text.matchAll(/<@!?(\d+)>/g)) {
    const username = post.mentions?.[match[1]];
    if (!username) continue;
    const mention = document.createElement("span");
    mention.className = "mention";
    mention.textContent = "@" + username;
    body.append(post.text.slice(start, match.index), mention);
    start = match.index + match[0].length;
  }
  if (start < post.text.length) body.append(post.text.slice(start));
  if (post.image) {
    body.after(picture(post.image, "media", "Image shared by " + post.author));
  }

  const score = element.querySelector(".score");
  for (const emoji of emojis) {
    if (customEmoji.test(emoji)) {
      score.append(picture(`https://cdn.discordapp.com/emojis/${emoji}.png`, "", ""));
    } else {
      score.append(emoji);
    }
  }
  score.append(String(post.points));
  element.querySelector("a").href = post.url;
  return element;
}

function render() {
  const board = boards.find(item => String(item.id) === selectedId);
  const posts = board?.posts ?? [];
  const sorted = topFirst ? [...posts].sort((a, b) => b.points - a.points) : posts;
  sizes.disconnect();
  feed.replaceChildren(...sorted.map(post => card(post, board.emojis)));
  for (const item of feed.children) sizes.observe(item);
  count.textContent = posts.length + (posts.length === 1 ? " post" : " posts");
  showBoardStatus();
}

function updateBoards(next) {
  if (!next.some(board => String(board.id) === selectedId)) {
    selectedId = next.length ? String(next[0].id) : "";
  }
  const currentOptions = [...select.options].map(option => [option.value, option.text]);
  const options = next.map(board => [
    String(board.id), [...board.emojis.filter(emoji => !customEmoji.test(emoji)), board.name].join(" "),
  ]);
  if (JSON.stringify(options) !== JSON.stringify(currentOptions)) {
    select.replaceChildren(...options.map(([value, label]) => new Option(label, value)));
  }
  select.value = selectedId;
  picker.hidden = next.length < 2;
  boards = next;
  render();
}

select.addEventListener("change", () => {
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
  else showStatus(board ? "No posts on this board yet." : "No boards are available.");
}

async function update() {
  try {
    let response = await fetch("./boards.json", { cache: "no-store" });
    const legacy = response.status === 404;
    if (legacy) response = await fetch("./feed.json", { cache: "no-store" });
    if (response.status === 401) {
      feed.replaceChildren();
      count.textContent = "";
      window.location.replace("/");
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
