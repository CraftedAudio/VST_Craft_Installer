(() => {
  const data = window.VST_DATA;
  const suites = data.suites;
  const byId = new Map(suites.map((suite) => [suite.id, suite]));
  const root = document.documentElement;
  const list = document.getElementById("suite-list");
  const themeToggle = document.getElementById("theme-toggle");
  const foldersToggle = document.getElementById("folders-toggle");
  const foldersPanel = document.getElementById("folders-panel");
  const pluginList = document.getElementById("plugin-list");
  const pluginDetail = document.getElementById("plugin-detail");
  const pluginSearch = document.getElementById("plugin-search");
  const pluginEmpty = document.getElementById("plugin-empty");
  const toast = document.getElementById("toast");
  const selectedPlugins = new Map(
    suites.map((suite) => [suite.id, suite.defaultPlugin]),
  );

  const state = {
    suiteId: data.defaultSuite,
    pluginName: null,
    query: "",
  };

  let toastTimer = null;

  const escapeHtml = (value) =>
    String(value).replace(/[&<>"']/g, (char) => ({
      "&": "&amp;",
      "<": "&lt;",
      ">": "&gt;",
      '"': "&quot;",
      "'": "&#39;",
    })[char]);

  const plural = (count, one, many) =>
    `${count} ${count === 1 ? one : many}`;

  const currentSuite = () => byId.get(state.suiteId);

  function allPlugins(suite) {
    return suite.series.flatMap((group) =>
      group.plugins.map((plugin) => ({
        ...plugin,
        series: group.name,
      })),
    );
  }

  function findPlugin(suite, name) {
    return allPlugins(suite).find((plugin) => plugin.name === name) || null;
  }

  function matchingGroups(suite, query) {
    const terms = query
      .toLocaleLowerCase()
      .split(/\s+/)
      .filter(Boolean);

    return suite.series
      .map((group) => {
        const items = group.plugins.filter((plugin) => {
          const haystack = [
            plugin.name,
            plugin.kind,
            plugin.description,
            group.name || "",
          ].join(" ").toLocaleLowerCase();
          return terms.every((term) => haystack.includes(term));
        });
        return { ...group, items };
      })
      .filter((group) => group.items.length > 0);
  }

  function renderSuiteList() {
    list.innerHTML = suites
      .map((suite) => {
        const count = allPlugins(suite).length;
        return `
          <button class="suite-item" type="button" data-id="${suite.id}"
                  aria-pressed="${suite.id === state.suiteId}">
            <img class="suite-avatar only-dark" src="../../assets/emblems/${suite.id}-dark.png"
                 alt="${escapeHtml(suite.name)} emblem">
            <img class="suite-avatar only-light" src="../../assets/emblems/${suite.id}-light.png"
                 alt="${escapeHtml(suite.name)} emblem">
            <span class="suite-copy">
              <span class="suite-name">${escapeHtml(suite.name)}</span>
              <span class="suite-meta">
                <span class="led" aria-hidden="true"></span>
                New <span aria-hidden="true">·</span> ${plural(count, "plug-in", "plug-ins")}
              </span>
            </span>
            <svg class="icon suite-chevron" aria-hidden="true"><use href="#i-arrow"></use></svg>
          </button>`;
      })
      .join("");

    document.getElementById("suite-count").textContent = suites.length;
    document.getElementById("library-summary").textContent =
      `${plural(suites.length, "new suite", "new suites")} from ${data.release.version}.`;
  }

  function syncSuiteSelection() {
    for (const item of list.querySelectorAll(".suite-item")) {
      item.setAttribute("aria-pressed", String(item.dataset.id === state.suiteId));
    }
  }

  function renderSuiteSummary() {
    const suite = currentSuite();
    const plugins = allPlugins(suite);
    const total = plugins.length;
    const seriesCount = suite.series.length;

    document.getElementById("suite-heading").textContent = suite.name;
    document.getElementById("suite-description").textContent = suite.description;

    for (const theme of ["dark", "light"]) {
      const emblem = document.getElementById(`suite-emblem-${theme}`);
      emblem.src = `../../assets/emblems/${suite.id}-${theme}.png`;
      emblem.alt = `${suite.name} emblem`;
    }

    const facts = [
      `<span><strong>${total}</strong> ${total === 1 ? "plug-in" : "plug-ins"}</span>`,
    ];
    if (seriesCount > 1) {
      facts.push(`<span><strong>${seriesCount}</strong> series</span>`);
    }
    facts.push(
      `<span><strong>${suite.mb}</strong> MB download</span>`,
      "<span>VST3 + CLAP</span>",
      `<span><strong>${suite.guides}</strong> PDF ${suite.guides === 1 ? "guide" : "guides"}</span>`,
    );
    document.getElementById("suite-facts").innerHTML = facts.join("");

    pluginSearch.placeholder = `Search ${plural(total, "plug-in", "plug-ins")}`;
    pluginSearch.setAttribute("aria-label", `Search ${suite.name} plug-ins`);
  }

  function renderPluginList() {
    const suite = currentSuite();
    const total = allPlugins(suite).length;
    const groups = matchingGroups(suite, state.query);
    const visibleCount = groups.reduce((count, group) => count + group.items.length, 0);
    const isSearching = state.query.length > 0;
    const grouped = suite.series.length > 1;

    document.getElementById("plugin-count").textContent = isSearching
      ? `${visibleCount} of ${total}`
      : String(total);

    pluginList.innerHTML = groups
      .map((group) => {
        const heading = grouped
          ? `<div class="plugin-group-head">
               <span>${escapeHtml(group.name)}</span>
               <span>${group.items.length}</span>
             </div>`
          : "";
        const rows = group.items
          .map(
            (plugin) => `
              <button class="plugin-item" type="button" data-plugin="${escapeHtml(plugin.name)}"
                      aria-pressed="${plugin.name === state.pluginName}">
                <span class="plugin-item-copy">
                  <span class="plugin-name">${escapeHtml(plugin.name)}</span>
                  <span class="plugin-kind">${escapeHtml(plugin.kind)}</span>
                </span>
                <svg class="icon plugin-chevron" aria-hidden="true"><use href="#i-arrow"></use></svg>
              </button>`,
          )
          .join("");
        return `<section class="plugin-group" aria-label="${escapeHtml(group.name || `${suite.name} plug-ins`)}">
                  ${heading}
                  ${rows}
                </section>`;
      })
      .join("");

    pluginEmpty.hidden = visibleCount > 0;
    pluginEmpty.textContent = visibleCount > 0
      ? ""
      : `No plug-ins match “${state.query}”. Try a name, role, or description.`;
  }

  function syncPluginSelection() {
    for (const item of pluginList.querySelectorAll(".plugin-item")) {
      item.setAttribute("aria-pressed", String(item.dataset.plugin === state.pluginName));
    }
  }

  function renderPluginDetail() {
    const suite = currentSuite();
    const plugins = allPlugins(suite);
    const plugin = findPlugin(suite, state.pluginName) || plugins[0];
    if (!plugin) {
      return;
    }

    state.pluginName = plugin.name;
    selectedPlugins.set(suite.id, plugin.name);

    const index = plugins.findIndex((item) => item.name === plugin.name);
    const seriesPrefix = plugin.series ? `${plugin.series} · ` : "";
    const total = plugins.length;

    pluginDetail.innerHTML = `
      <figure class="preview-stage">
        <img class="preview-image" src="${escapeHtml(plugin.image)}"
             alt="${escapeHtml(plugin.name)} plug-in interface">
      </figure>
      <div class="plugin-summary">
        <div class="plugin-title-row">
          <h2 id="plugin-heading">${escapeHtml(plugin.name)}</h2>
          <span class="role-label">${escapeHtml(plugin.kind)}</span>
        </div>
        <p class="plugin-position">${escapeHtml(seriesPrefix)}Plug-in ${index + 1} of ${total}</p>
        <p class="plugin-description">${escapeHtml(plugin.description)}</p>
        <p class="plugin-specs">
          <span>PDF user guide included</span>
          <span>VST3 + CLAP</span>
          <span>Windows + macOS</span>
        </p>
      </div>
      <p class="plugin-note">
        <span class="led" aria-hidden="true"></span>
        <span>Included in <strong>${escapeHtml(suite.name)}</strong> — installed with
          all ${plural(total, "plug-in", "plug-ins")} and their user guides.</span>
      </p>`;

    pluginDetail.scrollTop = 0;
    pluginDetail.classList.remove("is-entering");
    void pluginDetail.offsetWidth;
    pluginDetail.classList.add("is-entering");
  }

  function selectSuite(id) {
    if (!byId.has(id) || id === state.suiteId) {
      return;
    }

    state.suiteId = id;
    state.pluginName = selectedPlugins.get(id) || byId.get(id).defaultPlugin;
    state.query = "";
    pluginSearch.value = "";

    syncSuiteSelection();
    renderSuiteSummary();
    renderPluginList();
    renderPluginDetail();
    pluginList.scrollTop = 0;
    requestAnimationFrame(revealSelectedPlugin);
  }

  function revealSelectedPlugin() {
    const selected = pluginList.querySelector('.plugin-item[aria-pressed="true"]');
    if (!selected) {
      return;
    }

    const listBounds = pluginList.getBoundingClientRect();
    const itemBounds = selected.getBoundingClientRect();
    if (itemBounds.top < listBounds.top || itemBounds.bottom > listBounds.bottom) {
      selected.scrollIntoView({ block: "center", inline: "nearest" });
    }
  }

  function selectPlugin(name, { fromKeyboard = false } = {}) {
    const suite = currentSuite();
    if (!findPlugin(suite, name)) {
      return;
    }
    if (name === state.pluginName) {
      return;
    }

    state.pluginName = name;
    selectedPlugins.set(suite.id, name);
    syncPluginSelection();
    renderPluginDetail();

    if (fromKeyboard) {
      const selected = pluginList.querySelector('[data-plugin][aria-pressed="true"]');
      if (selected) {
        selected.focus();
      }
    }
  }

  function showPreviewNotice() {
    toast.textContent =
      "This is a design preview. Installation controls are not wired in yet.";
    toast.classList.add("is-visible");
    window.clearTimeout(toastTimer);
    toastTimer = window.setTimeout(() => {
      toast.classList.remove("is-visible");
    }, 3600);
  }

  function savedTheme() {
    try {
      return localStorage.getItem("vst-craft-theme");
    } catch (_) {
      return null;
    }
  }

  function setTheme(theme, persist = true) {
    root.dataset.theme = theme;
    const next = theme === "dark" ? "light" : "dark";
    const label = `Switch to ${next} theme`;
    themeToggle.setAttribute("aria-label", label);
    themeToggle.setAttribute("title", label);
    if (persist) {
      try {
        localStorage.setItem("vst-craft-theme", theme);
      } catch (_) {
        // The preview still works when storage is disabled for local files.
      }
    }
  }

  document.getElementById("release-version").textContent = data.release.version;
  document.getElementById("release-date").textContent = data.release.date;

  const deepLink = new URLSearchParams(location.search);
  const requestedSuite = deepLink.get("suite");
  if (requestedSuite && byId.has(requestedSuite)) {
    state.suiteId = requestedSuite;
  }
  const requestedPlugin = deepLink.get("plugin");
  if (requestedPlugin && findPlugin(currentSuite(), requestedPlugin)) {
    selectedPlugins.set(state.suiteId, requestedPlugin);
  }

  renderSuiteList();
  state.pluginName = selectedPlugins.get(state.suiteId);
  renderSuiteSummary();
  renderPluginList();
  renderPluginDetail();
  setTheme(root.dataset.theme, false);
  if (requestedPlugin) {
    requestAnimationFrame(revealSelectedPlugin);
  }

  list.addEventListener("click", (event) => {
    const item = event.target.closest(".suite-item");
    if (item) {
      selectSuite(item.dataset.id);
    }
  });

  pluginList.addEventListener("click", (event) => {
    const item = event.target.closest(".plugin-item");
    if (item) {
      selectPlugin(item.dataset.plugin);
    }
  });

  pluginList.addEventListener("keydown", (event) => {
    const item = event.target.closest(".plugin-item");
    if (!item) {
      return;
    }

    const items = [...pluginList.querySelectorAll(".plugin-item")];
    const index = items.indexOf(item);
    let nextIndex = null;

    if (event.key === "ArrowDown") {
      nextIndex = Math.min(index + 1, items.length - 1);
    } else if (event.key === "ArrowUp") {
      nextIndex = Math.max(index - 1, 0);
    } else if (event.key === "Home") {
      nextIndex = 0;
    } else if (event.key === "End") {
      nextIndex = items.length - 1;
    }

    if (nextIndex === null) {
      return;
    }

    event.preventDefault();
    const next = items[nextIndex];
    next.focus();
    selectPlugin(next.dataset.plugin);
  });

  pluginSearch.addEventListener("input", () => {
    state.query = pluginSearch.value.trim();
    renderPluginList();

    const visible = matchingGroups(currentSuite(), state.query)
      .flatMap((group) => group.items);
    if (visible.length > 0 && !visible.some((plugin) => plugin.name === state.pluginName)) {
      state.pluginName = visible[0].name;
      selectedPlugins.set(state.suiteId, state.pluginName);
      syncPluginSelection();
      renderPluginDetail();
    }
  });

  pluginSearch.addEventListener("keydown", (event) => {
    if (event.key === "ArrowDown") {
      const first = pluginList.querySelector(".plugin-item");
      if (first) {
        event.preventDefault();
        first.focus();
      }
    } else if (event.key === "Escape" && pluginSearch.value) {
      event.preventDefault();
      pluginSearch.value = "";
      pluginSearch.dispatchEvent(new Event("input", { bubbles: true }));
    }
  });

  for (const button of document.querySelectorAll("[data-preview-action]")) {
    button.addEventListener("click", showPreviewNotice);
  }

  themeToggle.addEventListener("click", () => {
    setTheme(root.dataset.theme === "dark" ? "light" : "dark");
  });

  foldersToggle.addEventListener("click", () => {
    const expanded = foldersToggle.getAttribute("aria-expanded") === "true";
    foldersToggle.setAttribute("aria-expanded", String(!expanded));
    foldersPanel.hidden = expanded;
  });

  const systemTheme = matchMedia("(prefers-color-scheme: dark)");
  const forcedTheme = new URLSearchParams(location.search).get("theme");
  systemTheme.addEventListener("change", (event) => {
    if (forcedTheme !== "light" && forcedTheme !== "dark" && !savedTheme()) {
      setTheme(event.matches ? "dark" : "light", false);
    }
  });
})();
