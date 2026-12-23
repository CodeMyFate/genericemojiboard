const feed = document.querySelector("#feed");
const statusLine = document.querySelector("#status");
const notice = statusLine.closest("aside");
const count = document.querySelector("#count");
const template = document.querySelector("#post-template");
let posts = [];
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

function card(post) {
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
  body.textContent = post.text;
  if (post.image) {
    body.after(picture(post.image, "media", "Image shared by " + post.author));
  }

  element.querySelector(".score").textContent = "😭 " + post.points;
  element.querySelector("a").href = post.url;
  return element;
}

function render() {
  const sorted = topFirst ? [...posts].sort((a, b) => b.points - a.points) : posts;
  sizes.disconnect();
  feed.replaceChildren(...sorted.map(card));
  for (const item of feed.children) sizes.observe(item);
  count.textContent = posts.length + (posts.length === 1 ? " post" : " posts");
}

document.querySelector('[data-ph-toggle="sort"]').addEventListener("ph:change", event => {
  topFirst = event.detail.value === "top";
  if (previous !== undefined) render();
});

function showStatus(message) {
  if (message !== statusLine.textContent) statusLine.textContent = message;
  notice.hidden = !message;
}

async function update() {
  try {
    const response = await fetch("./feed.json", { cache: "no-store" });
    if (response.status === 401) {
      feed.replaceChildren();
      count.textContent = "";
      window.location.replace("/");
      return;
    }
    if (!response.ok) throw new Error("Feed request failed");

    const data = await response.text();
    if (data !== previous) {
      posts = JSON.parse(data);
      render();
      previous = data;
    }
    showStatus(posts.length ? "" : "No posts yet. React with 😭 in Discord to get started.");
  } catch {
    showStatus("Couldn’t refresh posts. Retrying shortly…");
  }
  setTimeout(update, 10000);
}

update();
