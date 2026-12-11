/* 相机照片工具 · PowerPoint 任务窗格
 *
 * 流程：检查本地服务 → 看相机 → 逐页 getImageAsBase64 → 传给本地服务转 JPG
 *      → 本地服务接续相机编号写卡 → 报告结果
 */
(function () {
  "use strict";

  // 页面从 GitHub Pages 加载时，API 在 127.0.0.1 的本地服务上；
  // 直接在本地服务里打开（调试）时保持同源相对路径。
  var localPage = location.hostname === "127.0.0.1" || location.hostname === "localhost";
  var portParam = new URLSearchParams(location.search).get("port") || "8766";
  var API = localPage ? "" : "https://127.0.0.1:" + portParam;
  var state = { camera: null, total: 0, busy: false, supportsExport: false };

  function $(id) { return document.getElementById(id); }
  function show(id, on) { $(id).classList.toggle("hidden", !on); }

  function setDot(status) {
    var dot = $("dot");
    dot.className = "dot" + (status === "on" ? " on" : status === "off" ? " off" : "");
    dot.title = status === "on" ? "本地服务已连接" : status === "off" ? "本地服务未连接" : "正在检查";
  }

  async function getJSON(path, opts) {
    var r = await fetch(API + path, Object.assign({ cache: "no-store" }, opts || {}));
    var text = await r.text();
    var data;
    try { data = text ? JSON.parse(text) : {}; } catch (e) { data = { ok: false, error: text }; }
    return { status: r.status, data: data };
  }

  // ------------------------------------------------------------------
  // 环境
  // ------------------------------------------------------------------
  function supportsImageExport() {
    try {
      return Office.context.requirements.isSetSupported("PowerPointApi", "1.8");
    } catch (e) {
      return false;
    }
  }

  /// 直接在浏览器里打开（没有 Office 宿主）—— 界面照常显示，方便调试和截图
  function inOffice() {
    try {
      return !!(typeof Office !== "undefined" && Office.context && Office.context.host);
    } catch (e) {
      return false;
    }
  }

  async function init() {
    var ok = await checkHealth();
    if (!ok) {
      // PowerPoint 里：尝试用 ccr:// 把桌面程序拉起来，然后等它就绪
      if (inOffice()) launchApp();
      return;
    }
    await afterOnline();
  }

  async function afterOnline() {
    state.supportsExport = supportsImageExport();
    if (!inOffice()) {
      // 浏览器预览：不导出，但把界面完整画出来
      await loadCamera();
      show("optCard", true);
      show("import", true);
      $("import").textContent = "开始导入（需在 PowerPoint 里使用）";
      return;
    }
    if (!state.supportsExport) {
      show("legacyCard", true);
      try {
        $("legacyPath").textContent = "当前文件：" + Office.context.document.url;
      } catch (e) { /* 未保存的文件没有 url */ }
      show("import", false);
      return;
    }
    await loadCamera();
    show("optCard", true);
    show("import", true);
  }

  var launchTried = false;
  function launchApp() {
    if (launchTried) { waitForService(); return; }
    launchTried = true;
    var frame = document.createElement("iframe");
    frame.style.display = "none";
    frame.src = "ccr://start";
    document.body.appendChild(frame);
    setTimeout(function () {
      if (frame.parentNode) frame.parentNode.removeChild(frame);
    }, 2500);
    waitForService();
  }

  async function waitForService() {
    $("offline-detail").textContent = "正在启动相机照片工具，连上后会自动继续…";
    for (var i = 0; i < 30; i++) {
      await new Promise(function (r) { setTimeout(r, 1000); });
      if (await checkHealth()) {
        $("offline-detail").textContent = "";
        await afterOnline();
        return;
      }
      $("offline-detail").textContent =
        "正在启动相机照片工具… " + (i + 1) + "s（首次启动约 2–5 秒）";
    }
    $("offline-detail").textContent =
      "还没连上。请手动双击 camera-renamer.exe，然后点「重新检测」。";
  }

  async function checkHealth() {
    try {
      var r = await getJSON("/api/health");
      if (r.status === 200 && r.data.ok) {
        setDot("on");
        show("offline", false);
        $("ver").textContent = r.data.version || "–";
        return true;
      }
      throw new Error("HTTP " + r.status);
    } catch (e) {
      setDot("off");
      show("offline", true);
      show("camCard", false);
      show("optCard", false);
      show("import", false);
      $("offline-detail").textContent = "连接 " + location.host + " 失败：" + e.message;
      return false;
    }
  }

  async function loadCamera() {
    var r = await getJSON("/api/cameras");
    var cams = (r.data && r.data.cameras) || [];
    state.camera = cams[0] || null;
    var box = $("camInfo");

    if (!state.camera) {
      box.innerHTML =
        '<p class="err" style="color:#c42b1c">未检测到相机存储卡</p>' +
        '<p class="hint">确认卡已插好，且卡里有 <code>DCIM\\100MEDIA</code> 这类目录。' +
        "空卡请先用相机拍两张，或用相机格式化一次。</p>";
      show("camCard", true);
      $("import").disabled = true;
      return;
    }

    var c = state.camera;
    box.innerHTML =
      '<div class="path">' + escapeHtml(c.target) + "</div>" +
      '<div class="hint">已有 ' + c.count + " 张 · 最后一张 " + escapeHtml(c.lastFile) + "</div>" +
      '<div class="tagline">' +
      '<span class="tag">下一张 ' + escapeHtml(c.nextName) + "</span>" +
      '<span class="tag gray">' + c.digits + " 位编号</span>" +
      (c.overflow ? '<span class="tag bad">编号将溢出</span>' : "") +
      "</div>";
    show("camCard", true);
    $("import").disabled = false;
  }

  function escapeHtml(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  // ------------------------------------------------------------------
  // 导出
  // ------------------------------------------------------------------
  async function slideIndices(scope) {
    return await PowerPoint.run(async function (ctx) {
      var slides = scope === "selected"
        ? ctx.presentation.getSelectedSlides()
        : ctx.presentation.slides;
      slides.load("items");
      await ctx.sync();
      return slides.items.map(function (s) { return s.index; });
    });
  }

  async function slideImage(index, width) {
    return await PowerPoint.run(async function (ctx) {
      var slide = ctx.presentation.slides.getItemAt(index);
      var res = slide.getImageAsBase64({ width: width });
      await ctx.sync();
      return res.value;
    });
  }

  // ------------------------------------------------------------------
  // 主流程
  // ------------------------------------------------------------------
  async function runImport() {
    if (state.busy) return;
    if (!inOffice()) {
      show("resultCard", true);
      renderError("这个面板要在 PowerPoint 里使用：开始 → 相机照片工具 → 导入到相机。");
      return;
    }
    state.busy = true;
    var btn = $("import");
    btn.disabled = true;

    var scope = $("scope").value;
    var width = parseInt($("width").value, 10) || 1920;
    var conflict = parseInt($("conflict").value, 10) || 0;

    show("resultCard", false);
    show("optCard", false);
    show("progressCard", true);
    $("progressTitle").textContent = "正在导出幻灯片…";
    $("progressBar").style.width = "0%";

    var session = null;
    try {
      var indices = await slideIndices(scope);
      if (!indices.length) throw new Error(scope === "selected" ? "没有选中任何幻灯片" : "这份演示文稿没有幻灯片");
      state.total = indices.length;

      var created = await getJSON("/api/sessions", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify({ mode: "camera", conflict: conflict, expected: indices.length })
      });
      if (!created.data.ok) {
        throw new Error(created.data.error || "无法创建导入会话");
      }
      session = created.data;
      state.session = session;

      if (session.warnings && session.warnings.length) {
        $("progressText").textContent = session.warnings.join("；");
      }

      for (var i = 0; i < indices.length; i++) {
        $("progressText").textContent =
          "第 " + (i + 1) + " / " + indices.length + " 页 → " +
          (session.camera ? session.camera.nextName : "准备写卡");
        var b64 = await slideImage(indices[i], width);
        if (!b64) throw new Error("第 " + (i + 1) + " 页导出为空");

        var up = await getJSON("/api/sessions/" + session.session + "/slides", {
          method: "POST",
          headers: { "Content-Type": "application/json" },
          body: JSON.stringify({ index: i, data: b64 })
        });
        if (!up.data.ok) throw new Error(up.data.error || "第 " + (i + 1) + " 页上传失败");

        $("progressText").textContent = "第 " + (i + 1) + " / " + indices.length + " 页 → " + (up.data.name || "");
        $("progressBar").style.width = Math.round(((i + 1) / indices.length) * 82) + "%";
      }

      $("progressTitle").textContent = "正在写入存储卡…";
      $("progressText").textContent = "接续编号、复制到 " + session.target;
      $("progressBar").style.width = "92%";

      var done = await getJSON("/api/sessions/" + session.session + "/commit", {
        method: "POST",
        headers: { "Content-Type": "application/json" },
        body: "{}"
      });
      if (!done.data.ok && !done.data.imported) {
        throw new Error(done.data.error || done.data.aborted || "写入失败");
      }

      $("progressBar").style.width = "100%";
      show("progressCard", false);
      renderResult(done.data, session);
      show("resultCard", true);
      show("again", true);
      await loadCamera();
      return;
    } catch (e) {
      show("progressCard", false);
      show("optCard", true);
      renderError(e.message || String(e));
      show("resultCard", true);
      if (session && session.session) {
        // 别留下半截临时文件
        try { await fetch(API + "/api/sessions/" + session.session, { method: "DELETE" }); } catch (err) { }
      }
    } finally {
      state.busy = false;
      btn.disabled = false;
      show("import", true);
    }
  }

  function renderResult(d, session) {
    var cam = d.camera || (session && session.camera);
    var html = "";
    html += '<div class="kv"><span>结果</span><span class="' + (d.failed ? "bad" : "ok") + '">' +
      "写入 " + d.imported + " 张" +
      (d.skipped ? " · 跳过 " + d.skipped : "") +
      (d.failed ? " · 失败 " + d.failed : "") + "</span></div>";
    if (d.first) html += '<div class="kv"><span>首张</span><span>' + escapeHtml(d.first) + "</span></div>";
    if (d.last) html += '<div class="kv"><span>末张</span><span>' + escapeHtml(d.last) + "</span></div>";
    html += '<div class="kv"><span>位置</span><span>' + escapeHtml(d.target) + "</span></div>";
    if (cam && cam.nextName) {
      html += '<div class="kv"><span>下一张</span><span>' + escapeHtml(cam.nextName) + "</span></div>";
    }
    if (d.errors && d.errors.length) {
      html += '<p class="hint" style="color:#c42b1c">' + escapeHtml(d.errors.slice(0, 3).join("；")) + "</p>";
    }
    $("resultTitle").textContent = d.failed ? "导入完成（有失败）" : "导入完成";
    $("resultBody").innerHTML = html;
  }

  function renderError(msg) {
    $("resultTitle").textContent = "导入没有完成";
    $("resultBody").innerHTML =
      '<p class="bad">' + escapeHtml(msg) + "</p>" +
      '<p class="hint">卡上已写入的不会回滚；原文件没有被改动。</p>';
  }

  // ------------------------------------------------------------------
  // 事件
  // ------------------------------------------------------------------
  function bind() {
    $("launch").addEventListener("click", function () { launchApp(); });
    $("retry").addEventListener("click", async function () {
      if (await checkHealth()) {
        await afterOnline();
      }
    });
    $("refreshCam").addEventListener("click", loadCamera);
    $("import").addEventListener("click", runImport);
    $("again").addEventListener("click", function () {
      show("resultCard", false);
      show("optCard", true);
      show("import", true);
    });
  }

  bind();

  if (typeof Office !== "undefined" && Office.onReady) {
    Office.onReady(function () { init(); });
  } else {
    // 在浏览器里直接打开也能用（方便调试）
    init();
  }
})();
