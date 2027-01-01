(() => {
  "use strict";
  const dialog = document.querySelector("#film-dialog");

  // Pick one complete edit. Rotating the device must not restart the film.
  function prepare(video) {
    const phone = video.querySelector("source[media]");
    if (matchMedia(phone.media).matches) {
      video.poster = "assets/film/portrait.jpg";
      video.classList.add("portrait");
    } else if (video.dataset.poster) {
      video.poster = video.dataset.poster;
    }
    video.addEventListener("loadedmetadata", () => {
      video.classList.toggle("portrait", video.videoHeight > video.videoWidth);
    });
  }

  if (dialog) {
    const watch = document.querySelector(".watch");
    if (!dialog.showModal) return; // Keep the link to the standalone player.
    watch.setAttribute("aria-haspopup", "dialog");
    watch.addEventListener("click", event => {
      if (event.button || event.metaKey || event.ctrlKey || event.shiftKey || event.altKey) return;
      event.preventDefault();
      const video = dialog.querySelector("template").content.querySelector("video").cloneNode(true);
      prepare(video);
      dialog.append(video);
      dialog.showModal();
      // Native controls remain available when the browser blocks playback.
      video.play().catch(() => {});
    });
    dialog.querySelector("button").addEventListener("click", () => dialog.close());
    dialog.addEventListener("click", event => {
      if (event.target !== dialog) return;
      const box = dialog.getBoundingClientRect();
      if (event.clientX < box.left || event.clientX > box.right ||
          event.clientY < box.top || event.clientY > box.bottom) dialog.close();
    });
    dialog.addEventListener("close", () => {
      const video = dialog.querySelector("video");
      video.pause();
      video.remove();
      video.replaceChildren();
      video.load();
      if (!dialog.open) watch.focus({preventScroll:true});
    });
    window.addEventListener("pagehide", () => { if (dialog.open) dialog.close(); });
    return;
  }

  const player = document.querySelector("video.film");
  prepare(player);
  for (const stamp of document.querySelectorAll("#transcript time")) {
    const jump = document.createElement("button");
    jump.type = "button";
    jump.setAttribute("aria-label", "Play from " + stamp.textContent + " · " + stamp.nextElementSibling.textContent);
    stamp.replaceWith(jump);
    jump.append(stamp);
    jump.addEventListener("click", () => {
      player.currentTime = Number(stamp.dataset.start);
      player.play().catch(() => {});
      player.focus({preventScroll:true});
      player.scrollIntoView({block:"center", behavior:"instant"});
    });
  }
})();
