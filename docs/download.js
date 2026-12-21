// Fills the Download dialog from releases.json. A missing file leaves the
// button on /releases/latest. A bare .msi is still the installer: 0.2.3
// was published before the filename said "installer".
(function () {
  var dialog = document.getElementById("dl");
  var buttons = document.querySelectorAll("a.download");
  if (!dialog || !buttons.length) return;

  var ready = false;

  function kindOf(name) {
    var low = name.toLowerCase();
    if (low.endsWith(".msi")) return "installer";
    if (low.endsWith(".zip")) return "zip";
    return "";
  }

  function fill(data) {
    var base = "https://github.com/iamtew/jb2/releases/download/" + encodeURIComponent(data.tag) + "/";
    data.files.forEach(function (name) {
      var kind = kindOf(name);
      if (!kind) return;
      var link = dialog.querySelector('a[data-file="' + kind + '"]');
      var row = dialog.querySelector('[data-kind="' + kind + '"]');
      if (!link || !row) return;
      link.href = base + encodeURIComponent(name);
      link.hidden = false;
      row.hidden = false;
    });
  }

  fetch("releases.json")
    .then(function (res) { return res.ok ? res.json() : null; })
    .then(function (data) {
      if (!data || !data.tag || !Array.isArray(data.files)) return;
      fill(data);
      if (!dialog.querySelector("a[data-file][href]")) return;
      ready = true;
    })
    .catch(function () {});

  buttons.forEach(function (btn) {
    btn.addEventListener("click", function (event) {
      if (!ready) return;
      event.preventDefault();
      dialog.showModal();
    });
  });

  dialog.querySelectorAll("[data-dl-close]").forEach(function (btn) {
    btn.addEventListener("click", function () { dialog.close(); });
  });
  dialog.addEventListener("click", function (event) {
    if (event.target === dialog) dialog.close();
  });
})();
