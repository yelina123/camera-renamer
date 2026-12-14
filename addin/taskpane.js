/* 相机照片工具 · PowerPoint 任务窗格
 *
 * 流程：检查本地服务 → 看相机 → 逐页 getImageAsBase64 → 传给本地服务转 JPG
 *      → 本地服务接续相机编号写卡 → 报告结果
 *
 * 注意：Office 2019 批量授权版用 IE11（Trident）加载面板，只认 ES5。
 * 这里全部用 var / function / 回调，不用 async、Promise、fetch、
 * URLSearchParams、Object.assign，也不用 classList.toggle 的第二参数。
 * 改动时请保持 ES5 语法（CI 会用 acorn --ecma5 校验）。
 */
(function () {
  "use strict";

  // 页面直接从本机服务加载时（127.0.0.1），API 走同源相对路径；
  // 从别处（如 GitHub Pages）打开时指到本机 127.0.0.1。
  var localPage = location.hostname === "127.0.0.1" || location.hostname === "localhost";
  var portMatch = /[?&]port=(\d+)/.exec(location.search || "");
  var portParam = portMatch ? portMatch[1] : "8766";
  var API = localPage ? "" : "https://127.0.0.1:" + portParam;
  var state = { camera: null, total: 0, busy: false, supportsExport: false, legacy: false };

  function $(id) { return document.getElementById(id); }
  function show(id, on) {
    var el = $(id);
    if (!el) return;
    if (on) el.classList.remove("hidden");
    else el.classList.add("hidden");
  }

  function setDot(status) {
    var dot = $("dot");
    dot.className = "dot" + (status === "on" ? " on" : status === "off" ? " off" : "");
    dot.title = status === "on" ? "本地服务已连接" : status === "off" ? "本地服务未连接" : "正在检查";
  }

  function messageOf(e) {
    if (!e) return "未知错误";
    return e.message || String(e);
  }

  /// 面板跑在什么引擎里——IE11 和 WebView2 的表现差很多，排错时有用
  function engineName() {
    try {
      if (window.MSInputMethodContext && document.documentMode) return "IE " + document.documentMode;
      var ua = navigator.userAgent || "";
      if (ua.indexOf("Edg/") >= 0) return "Edge WebView2";
      if (ua.indexOf("Trident/") >= 0) return "IE 11";
      if (ua.indexOf("Chrome/") >= 0) return "Chromium";
    } catch (e) { /* ignore */ }
    return "未知引擎";
  }

  // ------------------------------------------------------------------
  // 极简 XHR（IE11 没有 fetch）
  // ------------------------------------------------------------------
  function request(method, path, body, cb) {
    var xhr = new XMLHttpRequest();
    var done = false;
    function finish(err, status, data) {
      if (done) return;
      done = true;
      cb(err, status, data);
    }
    try {
      xhr.open(method, API + path, true);
      if (body !== null && body !== undefined) {
        xhr.setRequestHeader("Content-Type", "application/json");
      }
      xhr.onreadystatechange = function () {
        if (xhr.readyState !== 4) return;
        var text = "";
        try { text = xhr.responseText || ""; } catch (e) { /* ignore */ }
        var data = {};
        if (text) {
          try { data = JSON.parse(text); } catch (e2) { data = { ok: false, error: text }; }
        }
        if (xhr.status === 0) {
          finish(new Error("连接被拒绝或超时"), 0, data);
          return;
        }
        finish(null, xhr.status, data);
      };
      xhr.send(body === undefined ? null : body);
    } catch (e3) {
      finish(e3, 0, {});
    }
  }

  function getJSON(path, cb) {
    request("GET", path, null, function (err, status, data) {
      cb(err, status, data);
    });
  }

  function postJSON(path, obj, cb) {
    request("POST", path, JSON.stringify(obj || {}), function (err, status, data) {
      cb(err, status, data);
    });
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

  /// 直接在浏览器里打开（没有 Office 宿主）—— 界面照常显示，方便调试
  function inOffice() {
    try {
      return !!(typeof Office !== "undefined" && Office.context && Office.context.host);
    } catch (e) {
      return false;
    }
  }

  // ------------------------------------------------------------------
  // 启动
  // ------------------------------------------------------------------
  function init() {
    checkHealth(function (ok) {
      if (!ok) {
        // 在 PowerPoint 里：尝试用 ccr:// 把桌面程序拉起来，然后等它就绪
        if (inOffice()) launchApp();
        return;
      }
      afterOnline();
    });
  }

  function afterOnline() {
    state.supportsExport = supportsImageExport();

    if (!inOffice()) {
      // 浏览器预览：不导出，但把界面完整画出来
      loadCamera(function () {});
      show("optCard", true);
      show("import", true);
      $("import").textContent = "开始导入（需在 PowerPoint 里使用）";
      return;
    }

    if (!state.supportsExport) {
      // Office 2019 及更早：没有 PowerPointApi 1.8 的逐页取图，
      // 改走 getFileAsync → 本机 PowerPoint 转换的旧版通道。
      state.legacy = true;
      show("legacyCard", true);
      show("scopeField", false);
      try {
        $("legacyPath").textContent = "当前文件：" + (Office.context.document.url || "未保存的演示文稿");
      } catch (e) { /* 未保存的文件没有 url */ }
      loadCamera(function () {});
      show("optCard", true);
      show("import", true);
      $("import").textContent = "开始导入";
      return;
    }

    show("legacyCard", false);
    loadCamera(function () {});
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

  function waitForService() {
    $("offline-detail").textContent = "正在启动相机照片工具，连上后会自动继续…";
    var n = 0;
    function tick() {
      checkHealth(function (ok) {
        if (ok) {
          $("offline-detail").textContent = "";
          afterOnline();
          return;
        }
        n++;
        if (n >= 30) {
          $("offline-detail").textContent =
            "还没连上。请手动双击 camera-renamer.exe，然后点「重新检测」。";
          return;
        }
        $("offline-detail").textContent =
          "正在启动相机照片工具… " + n + "s（首次启动约 2–5 秒）";
        setTimeout(tick, 1000);
      });
    }
    setTimeout(tick, 1000);
  }

  function checkHealth(cb) {
    getJSON("/api/health", function (err, status, data) {
      if (!err && status === 200 && data && data.ok) {
        setDot("on");
        show("offline", false);
        $("ver").textContent = data.version || "–";
        cb(true);
        return;
      }
      setDot("off");
      show("offline", true);
      show("camCard", false);
      show("optCard", false);
      show("import", false);
      var why = err ? messageOf(err) : ("HTTP " + status);
      $("offline-detail").textContent =
        "连接 " + (location.host || "127.0.0.1") + " 失败：" + why + "（" + engineName() + "）";
      cb(false);
    });
  }

  function loadCamera(cb) {
    getJSON("/api/cameras", function (err, status, data) {
      var cams = (!err && data && data.cameras) || [];
      state.camera = cams[0] || null;
      var box = $("camInfo");

      if (!state.camera) {
        box.innerHTML =
          '<p class="err" style="color:#c42b1c">未检测到相机存储卡</p>' +
          '<p class="hint">确认卡已插好，且卡里有 <code>DCIM\\100MEDIA</code> 这类目录。' +
          "空卡请先用相机拍两张，或用相机格式化一次。</p>";
        show("camCard", true);
        $("import").disabled = true;
        cb(false);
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
      cb(true);
    });
  }

  function escapeHtml(s) {
    return String(s == null ? "" : s)
      .replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;")
      .replace(/"/g, "&quot;");
  }

  // ------------------------------------------------------------------
  // 新版 Office：逐页 getImageAsBase64
  // ------------------------------------------------------------------
  function slideIndices(scope, cb) {
    var indices = [];
    try {
      PowerPoint.run(function (ctx) {
        var slides = scope === "selected"
          ? ctx.presentation.getSelectedSlides()
          : ctx.presentation.slides;
        slides.load("items");
        return ctx.sync().then(function () {
          var i;
          for (i = 0; i < slides.items.length; i++) indices.push(slides.items[i].index);
        });
      }).then(function () {
        cb(null, indices);
      }, function (e) {
        cb(e);
      });
    } catch (err) {
      cb(err);
    }
  }

  function slideImage(index, width, cb) {
    var b64 = null;
    try {
      PowerPoint.run(function (ctx) {
        var slide = ctx.presentation.slides.getItemAt(index);
        var res = slide.getImageAsBase64({ width: width });
        return ctx.sync().then(function () {
          b64 = res.value;
        });
      }).then(function () {
        cb(null, b64);
      }, function (e) {
        cb(e);
      });
    } catch (err) {
      cb(err);
    }
  }

  // ------------------------------------------------------------------
  // 旧版 Office（2019 及更早）：整份 pptx 交给本机 PowerPoint 转换
  // ------------------------------------------------------------------
  function getCurrentPptxBase64(cb) {
    try {
      if (!Office.context.document || !Office.context.document.getFileAsync) {
        cb(new Error("当前 Office 不支持读取演示文稿文件"));
        return;
      }
      Office.context.document.getFileAsync(
        Office.FileType.Compressed,
        { sliceSize: 4194304 },
        function (result) {
          if (result.status !== "succeeded") {
            var msg = result.error && result.error.message ? result.error.message : "未知错误";
            cb(new Error("读取演示文稿失败：" + msg));
            return;
          }
          var file = result.value;
          var sliceCount = file.sliceCount;
          var chunks = [];

          function closeThen(fn) {
            try {
              file.closeAsync(function () { fn(); });
            } catch (e) {
              fn();
            }
          }

          function nextSlice(index) {
            if (index >= sliceCount) {
              closeThen(function () {
                try {
                  var size = 0, i;
                  for (i = 0; i < chunks.length; i++) size += chunks[i].length;
                  var bytes = new Uint8Array(size);
                  var offset = 0;
                  for (i = 0; i < chunks.length; i++) {
                    bytes.set(chunks[i], offset);
                    offset += chunks[i].length;
                  }
                  cb(null, bytesToBase64(bytes));
                } catch (e2) {
                  cb(e2);
                }
              });
              return;
            }
            file.getSliceAsync(index, function (res) {
              if (res.status !== "succeeded") {
                closeThen(function () { cb(new Error("读取演示文稿分片失败")); });
                return;
              }
              try {
                var data = res.value.data;
                var arr = data instanceof Uint8Array ? data : new Uint8Array(data);
                chunks.push(arr);
              } catch (e3) {
                closeThen(function () { cb(e3); });
                return;
              }
              nextSlice(index + 1);
            });
          }

          nextSlice(0);
        }
      );
    } catch (e4) {
      cb(e4);
    }
  }

  function bytesToBase64(bytes) {
    var CHUNK = 0x8000;
    var parts = [];
    var i, j, s, sub;
    for (i = 0; i < bytes.length; i += CHUNK) {
      sub = bytes.subarray ? bytes.subarray(i, i + CHUNK) : bytes.slice(i, i + CHUNK);
      s = "";
      for (j = 0; j < sub.length; j++) s += String.fromCharCode(sub[j]);
      parts.push(s);
    }
    return btoa(parts.join(""));
  }

  // ------------------------------------------------------------------
  // 主流程
  // ------------------------------------------------------------------
  function runImport() {
    if (state.busy) return;
    if (!inOffice()) {
      show("resultCard", true);
      renderError("这个面板要在 PowerPoint 里使用：开始 → 相机照片工具 → 导入到相机。");
      return;
    }
    if (state.legacy) runLegacyImport();
    else runModernImport();
  }

  function beginImport(title) {
    state.busy = true;
    $("import").disabled = true;
    show("resultCard", false);
    show("optCard", false);
    show("progressCard", true);
    $("progressTitle").textContent = title;
    $("progressBar").style.width = "0%";
    $("progressText").textContent = "准备中…";
  }

  function endImport() {
    state.busy = false;
    $("import").disabled = false;
    show("import", true);
  }

  function abortImport(session, e) {
    show("progressCard", false);
    show("optCard", true);
    renderError(messageOf(e));
    show("resultCard", true);
    if (session && session.session) {
      // 别留下半截临时文件
      request("DELETE", "/api/sessions/" + session.session, null, function () {});
    }
    endImport();
  }

  function commitSession(session, fail, done) {
    $("progressTitle").textContent = "正在写入存储卡…";
    $("progressText").textContent = "接续编号、复制到 " + session.target;
    $("progressBar").style.width = "92%";
    postJSON("/api/sessions/" + session.session + "/commit", {}, function (err, status, result) {
      if (err || !result || (!result.ok && !result.imported)) {
        fail(new Error((result && (result.error || result.aborted)) || "写入失败"));
        return;
      }
      $("progressBar").style.width = "100%";
      show("progressCard", false);
      renderResult(result, session);
      show("resultCard", true);
      loadCamera(function () {});
      done();
    });
  }

  function runModernImport() {
    var scope = $("scope").value;
    var width = parseInt($("width").value, 10) || 1920;
    var conflict = parseInt($("conflict").value, 10) || 0;
    var session = null;

    beginImport("正在导出幻灯片…");

    function fail(e) { abortImport(session, e); }
    function done() { endImport(); }

    slideIndices(scope, function (err, indices) {
      if (err) return fail(err);
      if (!indices || !indices.length) {
        return fail(new Error(scope === "selected" ? "没有选中任何幻灯片" : "这份演示文稿没有幻灯片"));
      }
      state.total = indices.length;

      postJSON("/api/sessions", { mode: "camera", conflict: conflict, expected: indices.length }, function (err2, status2, created) {
        if (err2 || !created || !created.ok) {
          return fail(new Error((created && created.error) || "无法创建导入会话"));
        }
        session = created;
        state.session = session;
        if (session.warnings && session.warnings.length) {
          $("progressText").textContent = session.warnings.join("；");
        }

        var i = 0;
        function nextSlide() {
          if (i >= indices.length) return commitSession(session, fail, done);
          $("progressText").textContent =
            "第 " + (i + 1) + " / " + indices.length + " 页 → " +
            (session.camera ? session.camera.nextName : "准备写卡");
          var current = i;
          slideImage(indices[current], width, function (e3, b64) {
            if (e3) return fail(e3);
            if (!b64) return fail(new Error("第 " + (current + 1) + " 页导出为空"));
            postJSON("/api/sessions/" + session.session + "/slides", { index: current, data: b64 }, function (e4, s4, up) {
              if (e4 || !up || !up.ok) {
                return fail(new Error((up && up.error) || "第 " + (current + 1) + " 页上传失败"));
              }
              $("progressText").textContent = "第 " + (current + 1) + " / " + indices.length + " 页 → " + (up.name || "");
              $("progressBar").style.width = Math.round(((current + 1) / indices.length) * 82) + "%";
              i++;
              nextSlide();
            });
          });
        }
        nextSlide();
      });
    });
  }

  function runLegacyImport() {
    var width = parseInt($("width").value, 10) || 1920;
    var conflict = parseInt($("conflict").value, 10) || 0;
    var session = null;

    beginImport("正在读取当前演示文稿…");
    $("progressText").textContent = "由本机 PowerPoint 转换，大文件可能要十几秒";

    function fail(e) { abortImport(session, e); }
    function done() { endImport(); }

    function pollConvert() {
      var ticks = 0;
      function tick() {
        getJSON("/api/sessions/" + session.session, function (err, status, info) {
          if (err || status !== 200 || !info) {
            return fail(new Error((info && info.error) || "查询转换进度失败"));
          }
          if (info.converting) {
            ticks++;
            if (info.received > 0) {
              $("progressText").textContent = "已转换 " + info.received + " 张…";
            } else {
              $("progressText").textContent = "正在转换… " + Math.round(ticks * 0.6) + "s";
            }
            setTimeout(tick, 600);
            return;
          }
          if (info.error) return fail(new Error(info.error));
          if (!info.received) return fail(new Error("没有转换出任何幻灯片"));
          $("progressBar").style.width = "82%";
          commitSession(session, fail, done);
        });
      }
      setTimeout(tick, 400);
    }

    getCurrentPptxBase64(function (err, b64) {
      if (err) return fail(err);
      postJSON("/api/sessions", { mode: "camera", conflict: conflict, expected: 0 }, function (err2, s2, created) {
        if (err2 || !created || !created.ok) {
          return fail(new Error((created && created.error) || "无法创建导入会话"));
        }
        session = created;
        state.session = session;
        $("progressTitle").textContent = "正在导出幻灯片…";
        postJSON("/api/sessions/" + session.session + "/pptx", { data: b64, width: width }, function (err3, s3, started) {
          if (err3 || !started || !started.ok) {
            return fail(new Error((started && started.error) || "上传演示文稿失败"));
          }
          pollConvert();
        });
      });
    });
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
    $("retry").addEventListener("click", function () {
      checkHealth(function (ok) {
        if (ok) afterOnline();
      });
    });
    $("refreshCam").addEventListener("click", function () { loadCamera(function () {}); });
    $("import").addEventListener("click", runImport);
    $("again").addEventListener("click", function () {
      show("resultCard", false);
      show("optCard", true);
      show("import", true);
    });
  }

  bind();

  // Office.onReady 在真正的宿主里很快回调；在普通浏览器里没有宿主，永远不回调。
  // 加个看门狗：2 秒还没就绪就按「浏览器预览」启动，至少能把界面画出来。
  var started = false;
  function startOnce() {
    if (started) return;
    started = true;
    init();
  }
  if (typeof Office !== "undefined" && Office.onReady) {
    Office.onReady(function () { startOnce(); });
  }
  setTimeout(startOnce, 2000);
})();
