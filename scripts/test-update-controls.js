// Exercise the actual manager controls. IPC replies are local to this test.
async function checkUpdates(check, wait, get) {
  updateNotices.disconnected();
  const offer = (id,build) => ({id,current:{version:"0.2.0",build:1},latest:{version:"0.2.0",build}});
  let calls = [], kit = [], online = [], next;
  let offline = true;
  const checkNow = async () => { get("checkUpdates").click(); await wait(); };
  const shown = id => getComputedStyle(get(id)).display !== "none";
  const busy = () => get("checkUpdates").getAttribute("aria-disabled") === "true";
  const text = id => get(id).textContent;
  const tick = async () => { updateNotices.snapshot(offline); updateNotices.render(); await wait(); };
  window.__TAURI__.core.invoke = async (_, {method}) => {
    if (method === "state.snapshot") return {offline};
    if (!["apps.kitUpdates","apps.onlineUpdates","apps.releases"].includes(method)) return {};
    calls.push(method);
    if (method === "apps.kitUpdates") return kit;
    if (method === "apps.onlineUpdates") {
      if (next) { const task = next; next = null; return task(); }
      return online;
    }
    return {};
  };
  setRoute("connections");
  await tick();
  check(calls.join() === "apps.kitUpdates" && !shown("updateBanner"),"offline launch reached the network");
  await tick();
  check(calls.length === 1,"polled for updates on every snapshot");
  kit = [offer("hub",2)];
  await checkNow();
  check(shown("updateBanner") && !shown("viewReleases") && /Neural Hub/.test(text("updateTitle")),"missed local Hub build");
  get("reviewUpdates").click();
  check(ui.route === "apps" && document.activeElement === get("updatesHeading"),"review didn’t focus available updates");
  get("laterUpdates").click();
  check(!shown("updateBanner") && shown("updateCount") && shown("availableUpdates"),"snooze hid the update list");
  online = [offer("hub",2)];
  offline = false;
  await tick();
  check(!shown("updateBanner") && calls.at(-1) === "apps.onlineUpdates","going online lost snooze or skipped check");
  online = [offer("hub",3),offer("ovp",4)];
  await checkNow();
  check(shown("updateBanner") && text("updateCount") === "2" && /build 3/.test(text("updatesList")) &&
    /OVP Studio/.test(text("updatesList")) && !/build 2/.test(text("updatesList")),"newer build or duplicate offer");
  check(shown("viewReleases") && !calls.includes("apps.releases"),"opened Releases without a click");
  get("viewReleases").click(); await wait();
  check(calls.filter(x=>x==="apps.releases").length === 1,"release action");
  get("autoUpdates").click(); calls = [];
  offline=true; await tick();
  offline=false; await tick();
  check(!calls.length && !shown("updateBanner"),"automatic check after opt-out");
  kit = [];
  next = async () => { throw "NO_PUBLISHED_LIST"; };
  await checkNow();
  check(!shown("availableUpdates") && /No online list/.test(text("updateStatus")),"test kit missing list");
  kit = [offer("hub",5)];
  next = async () => { throw "UNREACHABLE"; };
  await checkNow();
  check(/check online/.test(text("updateStatus")) && /build 5/.test(text("updatesList")),"online outage hid local update");
  let late;
  next = () => new Promise(done => { late = done; });
  get("autoUpdates").click();
  await wait();
  await checkNow();
  late([offer("ovp",99)]); await wait();
  check(!/build 99/.test(text("updatesList")) && !busy(),"auto check overrode manual result");
  next = () => new Promise(done => { late = done; });
  get("checkUpdates").focus();
  get("checkUpdates").click();
  check(busy() && document.activeElement === get("checkUpdates"),"checking state or keyboard focus");
  const count = calls.length;
  get("checkUpdates").click();
  check(calls.length === count, "duplicate manual check");
  offline = true; await tick();
  late([offer("ovp",99)]); await wait();
  check(!shown("viewReleases") && !/build 99/.test(text("updatesList")) && !busy(),"stale online result while offline");
  check(/interrupted/.test(text("updateStatus")) && document.activeElement === get("checkUpdates"),"lost interrupted check");
  await checkNow();
  check(!/interrupted/.test(text("updateStatus")) && document.activeElement === get("checkUpdates"),"manual retry lost focus");
  updateNotices.disconnected(); updateNotices.render();
  check(!shown("availableUpdates") && !shown("updateBanner") && busy(),"disconnected state");
}
