<div align="center">

<img src="docs/images/banner.png" width="100%" alt="相机照片工具">

# 相机照片工具

**把照片导进相机，不该是一件手工活。**

拖一个文件夹到程序图标上 —— 排序、接编号、写进存储卡，只点一次「确认」。<br>
现在，PowerPoint 里点一下「导入到相机」也一样。

[![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D4?logo=windows&logoColor=white)](https://github.com/yelina123/camera-renamer/releases/latest)
[![Rust](https://img.shields.io/badge/Rust-1.82%2B-000000?logo=rust&logoColor=white)](https://www.rust-lang.org/)
[![egui](https://img.shields.io/badge/UI-egui%2Feframe-2563EB)](https://github.com/emilk/egui)
[![Release](https://img.shields.io/github/v/release/yelina123/camera-renamer?color=2563EB&label=release)](https://github.com/yelina123/camera-renamer/releases)
[![Downloads](https://img.shields.io/github/downloads/yelina123/camera-renamer/total?color=2563EB)](https://github.com/yelina123/camera-renamer/releases)
[![License: MITNC-1.0](https://img.shields.io/badge/License-MITNC--1.0-red.svg)](https://github.com/the-shop/mitnc/blob/main/LICENSE)

[下载 Windows 版](https://github.com/yelina123/camera-renamer/releases/latest)　·　[三步上手](#三步完事)　·　[PPT 插件](#powerpoint-插件)　·　[常见问题](#常见问题)

</div>

---

> **相机只认自己那套编号。**
> 翻卡看最后一张是几号、按顺序改名、再一张张拷进 `DCIM` —— 这套动作，这个工具替你做完。

## 三步，完事

| ①　插卡 | ②　拖文件夹 | ③　点确认 |
| :--: | :--: | :--: |
| 相机存储卡挂到电脑上 | 把文件夹拖进主界面（或拖到 exe 图标） | 看一眼首尾编号，点「确认导入」 |
| 自动扫 `DCIM`，读出最后一号 | 自然排序，`幻灯片 2` 排在 `10` 前面 | 复制进卡，源文件原地不动 |

点「导入到相机」后会先给你看一眼：目标目录、卡里已有多少张、首尾文件名、同名怎么处理、编号会不会溢出。确认后才开始写卡。

**两条退路**，都不会让你卡住：没识别到卡 → 打开主界面，文件已经加好；点「取消」→ 同样回主界面，规则随你改。

## 为什么用 Rust 重写

v1.6 是 Python + PySide6 的单文件程序。能跑，但带着 100 MB 的 Qt 运行时，启动要等解释器，拖拽启动还得先解压。

v2.0 换掉的不只是语言：

| | v1.6（Python） | v2.0（Rust） |
| :-- | :-- | :-- |
| 分发 | PyInstaller 打包的 Qt 运行时 | **单个 exe**，无依赖，目录随便挪 |
| 界面 | PySide6 + Fluent Widgets | egui / eframe，手写 Windows 11 风格 |
| 结构 | 1400 行 `main.py` | 4 个 crate，GUI / 命令行 / 插件共用一套逻辑 |
| 测试 | 3 个脚本，靠 offscreen 跑 | `cargo test`，纯逻辑不需要显示器 |
| 新增 | —— | **PowerPoint 插件**：编辑界面里点「导入到相机」 |

旧的 Python 实现完整留在 [`legacy/`](legacy/)，随时对照。

## 功能

| 能力 | 说明 |
| :-- | :-- |
| 🖱️ **拖拽启动** | 文件夹拖到 exe / 快捷方式上自动导入照片；`ppt` / `pptx` 拖上去直接转图写卡 |
| 📊 **PPT 插件** | PowerPoint 功能区顶部常驻「相机照片工具」独立选项卡，点「导入当前演示文稿」整份逐页写卡 |
| 🔢 **自然排序** | 按数字大小而非字典序：`1 → 2 → 3 → 10 → 11`；也能按时间、大小排 |
| 🏷️ **命名规则** | 前缀、起止号、补零位数、固定后缀、强制扩展名，实时预览新名字 |
| 🔍 **从示例识别** | 挑一张卡里已有的照片，自动反解出前缀、位数和起始号 |
| 📷 **相机识别** | 定位 `DCIM/100MEDIA`、`100CANON`、`100MSDCF`，读出最后一号并接续 |
| 💾 **三种输出** | 复制到新目录（默认）/ 原地重命名 / 直接导入相机 |
| 🔄 **批量替换** | 保留旧文件名、只换内容；左右两栏各自排序后一一对应 |
| ⌨️ **键盘** | `1` 导入 / `2` 更多 / `3` 设置；`Esc` 回到上一级 |

## PowerPoint 插件

演示文稿在电脑上，照片只能靠截图？现在点一下按钮，幻灯片直接变成相机里的照片。

1. **装一次**：程序 → 「设置」→「PowerPoint 插件」→「安装插件到 PowerPoint」。只动当前用户，不需要管理员。
2. **完全退出 PowerPoint 再打开**：功能区顶部出现常驻的 **「相机照片工具」选项卡**，里面是「导入当前演示文稿」和「打开工具」。
3. 点「导入当前演示文稿」：程序会把当前文稿（含未保存的修改）另存一份临时副本，转成 JPG 后接续相机编号写卡，原文件不动。
4. 进度走完，卡里就多出 `IMG_0149.JPG`、`IMG_0150.JPG`……

`jpg` / `pptx` 也仍然可以直接拖到程序或桌面快捷方式上导入；命令行 `ccr import-ppt` 同样可用。

```text
PowerPoint 功能区（COM 加载项）          主程序（camera-renamer.exe）
──────────────────────────────          ────────────────────────────────
「导入当前演示文稿」 ──临时 pptx 路径──▶  PowerPoint COM 后台转 JPG
                                        ├─ 按相机规则接续编号
                                        └─ 写进 DCIM\100CANON
```

**为什么用 COM 加载项而不是网页面板？** 独立选项卡要真正“常驻功能区”靠的是 Office 加载项命令；批量授权版 Office 2019 不支持这套命令，网页面板只能蹲在「开始 → 加载项」下拉里。COM 加载项在 Office 2016 / 2019 / 2021 / 365 上都能直接显示自定义选项卡，而且不依赖 IE11 / WebView、证书或后台 HTTP 服务。

旧版网页面板（`https://127.0.0.1:8766`、逐页 `getImageAsBase64()`）仍保留在「设置 → PowerPoint 插件」的备用入口里，给需要网页版或旧安装方式的环境使用。

**装好之后完全离线可用**：COM 加载项 DLL 已内嵌在 exe 里，安装时只写当前用户注册表和 `%LOCALAPPDATA%\camera-renamer\addin`，不联网、不需要管理员。程序目录挪动后启动一次主程序，插件会自动记住新路径。

安装细节、排错 → [`docs/addin.md`](docs/addin.md)

## 快速开始

### 下载即用

到 [Releases](https://github.com/yelina123/camera-renamer/releases/latest) 下 `camera-renamer-windows-x64.zip`，解压双击 `camera-renamer.exe`。不装任何东西，整个目录可以随便挪——**挪完之后如果装过 PPT 插件，去「设置 → PowerPoint 插件」再点一次「安装插件到 PowerPoint」**，因为开机启动和清单里记的都是绝对路径。

### 从源码构建

```bash
git clone https://github.com/yelina123/camera-renamer
cd camera-renamer
cargo build --release
# target/release/camera-renamer.exe（界面）、ccr.exe（命令行）
```

Rust 1.82+。Windows 不需要额外依赖；Linux 构建 GUI 需 `libx11`、`libgl`。

### 命令行

`ccr.exe` 和界面共用同一份逻辑，适合脚本和批处理：

```bash
ccr scan                                    # 列出相机与下一张编号
ccr import "D:\照片\婚礼" --yes              # 一键导入（等同拖拽启动）
ccr rename "D:\照片" --prefix DSC_ --start 129 --digits 4 --out "E:\DCIM\100MEDIA"
ccr rename "D:\照片" --prefix 100_ --start 1 --digits 4 --camera
ccr import-ppt 汇报.pptx --width 1920        # pptx → JPG → 接续写卡
ccr import-ppt 汇报.pptx --out "D:\导出"     # 只导成图片
ccr serve --https 8766 --http 8765           # 只跑本地服务（给插件用）
ccr addin manifest                           # 导出插件清单，手动侧载
```

## 细节说明

<details>
<summary><b>相机目录规则</b></summary>

```text
E:\DCIM\100MEDIA\100_0128.jpeg
│    │    │      │   └── 扩展名（沿用相机已有的）
│    │    │      └────── 编号（自动接续）
│    │    └───────────── 前缀（100_ / DSC_ / _MG_ …）
│    └────────────────── 目录名（3 位数字 + 字母：100MEDIA / 100CANON / 100MSDCF）
└──────────────────────── 盘符
```

一张卡上有多个 `DCIM` 子目录时，取「最近改动 + 文件最多」的那一个。

</details>

<details>
<summary><b>支持哪些格式</b></summary>

`jpg` `jpeg` `jpe` `png` `heic` `heif` `tif` `tiff` `bmp` `gif` `webp`
`cr2` `cr3` `nef` `arw` `dng` `raf` `orf` `rw2` `pef` `srw`

拖拽启动：图片 / 文件夹走照片导入，`.ppt` / `.pptx` 拖到程序或快捷方式上直接转成图片导入，其它文件跳过并提示数量。PPT 导入只写 JPEG —— 卡里若是 `100_0128.CR2` 这种命名，会自动改用 `.jpg`，不会出现「扩展名是 raw、内容是 JPEG」的假文件。

</details>

<details>
<summary><b>目标重名怎么办</b></summary>

| 策略 | 行为 |
| :-- | :-- |
| 跳过（默认） | 已存在的目标文件不动，只写缺失的 |
| 覆盖 | 直接替换目标文件 |
| 中止并报错 | 一发现重名就停下，一个都不写 |

</details>

<details>
<summary><b>设置存在哪</b></summary>

`~/.camera_renamer_settings.json`（Windows 是 `%USERPROFILE%`）。字段与 v1.x 完全一致，老用户升级后前缀、目录、备份开关都还在。删掉它就等于恢复默认。

</details>

## 项目结构

```text
camera-renamer/
├── crates/
│   ├── core/       # 纯逻辑：排序、相机识别、命名规则、导入/替换、设置
│   ├── ppt/        # pptx → 图片（PowerPoint COM / LibreOffice 兜底）
│   ├── service/    # 本地服务：插件页面 + 导入 API（https 8766 / http 8765）
│   └── app/        # 界面（egui）+ 命令行（ccr）
├── addin/          # 旧版网页面板（备用）：manifest、任务窗格、图标
├── addin-com/      # 独立选项卡 COM 加载项（原生 C 编译的 COM DLL，无 .NET 依赖）
├── assets/fonts/   # 内嵌 OPPO Sans
├── docs/images/    # 宣传图
└── legacy/         # v1.6 的 Python 实现，留作对照
```

分层的意义很直接：`camera-renamer.exe`、`ccr.exe`、PPT 插件服务调的是**同一份** `ccr-core`。三条入口生成的编号、冲突处理、排序结果一模一样，不会出现「界面能导、命令行导错」。

## 测试

```bash
cargo test --workspace     # core 19 + 集成 6 + PPT 2 + 服务 1
cargo test -p ccr-core
```

相机识别用 `CAMERA_TEST_ROOT` 指向临时目录模拟一张卡，不需要真插卡：

```bash
CAMERA_TEST_ROOT=/tmp/fakecam cargo run --bin ccr -- scan
```

## 常见问题

<details>
<summary><b>插了卡还是提示「未检测到相机」？</b></summary>

先确认卡里有 `DCIM` 目录，且子目录名是「3 位数字 + 字母」（`100MEDIA`、`100CANON`…）。新卡或刚格式化的卡可能还没这个结构 —— 先用相机拍两张。
</details>

<details>
<summary><b>会不会把卡里原有的照片弄乱？</b></summary>

不会。程序只往卡里**新增**文件，不改也不删已有照片；默认遇到同名直接跳过。源文件同样是复制，不移动。
</details>

<details>
<summary><b>编号超过位数了怎么办？</b></summary>

确认框和插件面板都会提前警告。相机一般只认固定位数（`9999` 之后会绕回或拒绝），建议换一个 `10x` 目录，或调整前缀。
</details>

<details>
<summary><b>PowerPoint 里找不到「相机照片工具」选项卡？</b></summary>

先确认已经点过「安装插件到 PowerPoint」，并且 PowerPoint 是**完全退出**后重开的（任务管理器里确认 `POWERPNT.EXE` 没了）。
还是不行，就打开「设置 → PowerPoint 插件 → 诊断」，看 COM 插件、DLL 文件、LoadBehavior 那几行。详见 [docs/addin.md](docs/addin.md)。
</details>

<details>
<summary><b>面板说「本地服务没有响应」？</b></summary>

后台服务没在跑，或者 8766 被别的程序占了。先打开 `camera-renamer.exe`：「设置 → PowerPoint 插件」里点「启动后台服务」，状态会变绿；被占用的话那里能看到原因，也可以换端口后重装一次清单。
</details>

<details>
<summary><b>没网还能用插件吗？</b></summary>

能，而且不需要预先联网。独立选项卡 COM 加载项 DLL 已经内嵌在 exe 里，装好后断网也能在功能区点「导入当前演示文稿」；旧版网页面板的页面、图标、接口也全部由本机 `127.0.0.1:8766` 派发。
</details>

<details>
<summary><b>支持 macOS / Linux 吗？</b></summary>

界面和逻辑跨平台，Linux 能跑（`cargo run`）；盘符枚举在 mac/Linux 走 `/Volumes`、`/media`。PowerPoint 插件只支持 Windows 桌面版。暂不承诺。
</details>

## 更新日志

- **v2.3.4** —— PPT 拖入导入改为整窗覆盖式体验：旋转动画 + 真实进度 + 完成/失败大提示，导入期间和完成后都会阻止重复导入；PowerPoint 插件功能暂停开发
- **v2.3.3** —— 补写即点即用（Click-to-Run）Office 的虚拟注册表登记，修复「COM 加载项」列表为空、选项卡不出现；安装时清理 PowerPoint 的加载项禁用/崩溃记录
- **v2.3.2** —— 修复 COM 加载项写错注册表位置（应写不带 `16.0` 的 `Office\PowerPoint\Addins`）；插件改为原生 COM DLL（x64/x86，不依赖 .NET）；安装后带「COM 激活自检」
- **v2.3.1** —— 修复独立选项卡在管理员 / 高完整性环境（UAC 关闭、PowerPoint 以管理员身份运行）加载失败：以管理员权限安装时同时写入本机登记（HKLM）
- **v2.3.0** —— 独立选项卡插件（COM 加载项）：功能区顶部常驻「相机照片工具」，不再进「加载项」下拉；高清图标打包进 exe
- **v2.2.0** —— PPT 拖到程序或桌面快捷方式上直接转图写卡；转换在后台完成，不弹 PowerPoint 窗口
- **v2.1.3** —— 兼容 Office 2019：面板脚本改纯 ES5（IE11 引擎可跑）；没有 PowerPointApi 1.8 时自动改用本机 PowerPoint 转换；`office.js` 也改由本机派发，真正离线
- **v2.1.2** —— 修复「装完在 PowerPoint 里找不到插件」：侧载清单搬出 Office 的缓存目录；设置页新增 **诊断**
- **v2.1** —— 插件完全离线（面板编进 exe，本机 `127.0.0.1` 派发），后台服务独立常驻，关窗口不断连
- **v2.0** —— Rust 重写（egui + 4 个 crate），主页收敛成「选照片 → 确认 → 写卡」，新增 PPT 插件与 `ccr import-ppt`

更早的版本见 [Releases](https://github.com/yelina123/camera-renamer/releases)。

## 致谢

- 界面基于 [egui](https://github.com/emilk/egui) / [eframe](https://github.com/emilk/egui/tree/master/crates/eframe)
- 本地服务基于 [tiny_http](https://github.com/tiny-http/tiny-http) + [rustls](https://github.com/rustls/rustls)
- 图片转码基于 [image](https://github.com/image-rs/image)
- 字体为 [OPPO Sans 4.0](https://open.oppomobile.com/)，免费商用，版权归 OPPO 广东移动通信有限公司所有
- v1.x 的界面思路来自 [PySide6-Fluent-Widgets](https://github.com/zhiyiYo/PyQt-Fluent-Widgets)

## 许可

[MIT](LICENSE) © yelina123
