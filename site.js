// Feature tabs: progressive enhancement. Without this file every screenshot shows.
document.documentElement.classList.remove("no-js");

document.querySelectorAll("[data-tabs]").forEach((root) => {
  const tabs = Array.from(root.querySelectorAll('[role="tab"]'));
  const select = (tab, focus) => {
    tabs.forEach((t) => {
      const on = t === tab;
      t.setAttribute("aria-selected", String(on));
      t.tabIndex = on ? 0 : -1;
      document.getElementById(t.getAttribute("aria-controls")).hidden = !on;
    });
    if (focus) tab.focus();
  };
  tabs.forEach((tab, i) => {
    tab.addEventListener("click", () => select(tab, false));
    tab.addEventListener("keydown", (e) => {
      const keys = { ArrowDown: i + 1, ArrowRight: i + 1, ArrowUp: i - 1, ArrowLeft: i - 1, Home: 0, End: tabs.length - 1 };
      if (!Object.hasOwn(keys, e.key)) return;
      e.preventDefault();
      select(tabs[(keys[e.key] + tabs.length) % tabs.length], true);
    });
  });
});

// Close the phone menu after choosing an in-page link.
document.querySelectorAll(".menu nav a").forEach((a) =>
  a.addEventListener("click", () => a.closest("details").removeAttribute("open"))
);

const packageNames = {
  deb: /^logilux_[\d.]+_amd64\.deb$/,
  rpm: /^logilux-[\d.]+-\d+\.x86_64\.rpm$/,
  appimage: /^Logilux-[\d.]+-x86_64\.AppImage$/,
  aur: /^logilux-bin-[\d.]+-aur\.tar\.gz$/,
};

async function linkPublishedDownloads() {
  const response = await fetch("https://api.github.com/repos/jonasthim/logilux/releases/latest");
  if (!response.ok) return;
  const release = await response.json();
  if (!/^v\d+\.\d+\.\d+$/.test(release.tag_name) || !Array.isArray(release.assets)) return;
  const releaseDirectory = `https://github.com/jonasthim/logilux/releases/download/${release.tag_name}/`;
  for (const link of document.querySelectorAll("[data-package]")) {
    const pattern = packageNames[link.dataset.package];
    const asset = release.assets.find((entry) => pattern?.test(entry.name));
    if (asset) link.href = `${releaseDirectory}${asset.name}`;
  }
}

// Every package link keeps its latest-release destination if the API is unavailable.
linkPublishedDownloads().catch(() => {});
