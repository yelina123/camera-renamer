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
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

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
| 🖱️ **拖拽启动** | 文件夹拖到 exe 图标上，自动跑完排序 → 改名 → 导入，只弹一次确认 |
| 📊 **PPT 插件** | PowerPoint「开始」选项卡里多一个「导入到相机」，整份演示文稿逐页写卡 |
| 🔢 **自然排序** | 按数字大小而非字典序：`1 → 2 → 3 → 10 → 11`；也能按时间、大小排 |
| 🏷️ **命名规则** | 前缀、起止号、补零位数、固定后缀、强制扩展名，实时预览新名字 |
| 🔍 **从示例识别** | 挑一张卡里已有的照片，自动反解出前缀、位数和起始号 |
| 📷 **相机识别** | 定位 `DCIM/100MEDIA`、`100CANON`、`100MSDCF`，读出最后一号并接续 |
| 💾 **三种输出** | 复制到新目录（默认）/ 原地重命名 / 直接导入相机 |
| 🔄 **批量替换** | 保留旧文件名、只换内容；左右两栏各自排序后一一对应 |
| ⌨️ **键盘** | `1` 导入 / `2` 更多 / `3` 设置；`Esc` 回到上一级 |

## PowerPoint 插件

演示文稿在电脑上，照片只能靠截图？现在点一下按钮，幻灯片直接变成相机里的照片。

1. **装一次**：程序 → 「设置」→「PowerPoint 插件」→「安装插件到 PowerPoint」。只动当前用户，不需要管理员。这一步会顺手把后台服务加进开机启动。
2. **重启 PowerPoint**，「开始」选项卡右侧出现 **相机照片工具 → 导入到相机**。
3. 面板里选范围、图片宽度、同名处理 —— 点「开始导入」。程序没开也不要紧：后台服务登录后就在待命，直接能用。
4. 进度条走完，卡里就多出 `IMG_0149.JPG`、`IMG_0150.JPG`……

```text
PowerPoint（任务窗格）                  后台服务（camera-renamer.exe --background）
────────────────────                  ─────────────────────────────────────
slide.getImageAsBase64()  ──PNG──▶    https://127.0.0.1:8766
  （PowerPointApi 1.8）                  ├─ 转 JPG（透明铺白，质量 92）
                                        ├─ 按相机规则接续编号
                                        └─ 写进 DCIM\100CANON
```

**为什么绕这一圈？** Office 加载项跑在沙箱里，碰不到磁盘；`getImageAsBase64()` 又是 PowerPoint 自己渲染的，字体、SmartArt、动画初始状态全都对——比任何第三方 pptx 渲染器都准。所以让页面取图，让本地服务落盘。

老版本 Office 没有 PowerPointApi 1.8 也不耽误：「更多功能 → PPT 文件」可以选一个 pptx，由桌面程序调用本机 PowerPoint 导出（失败再退 LibreOffice），或命令行 `ccr import-ppt`。

**装好之后完全离线可用**：面板页面、图标、接口全在 exe 里，由 `127.0.0.1:8766` 派发，不连 GitHub、不连任何服务器。唯一的前提是后台服务在跑——安装时已写进开机启动（`HKCU\...\Run`），登录后来就在。关掉设置窗口、关掉主界面都不影响它；后台常驻约 6 MB、CPU 基本为 0。想手动停掉，就在「设置 → PowerPoint 插件」点「停止后台服务」。

安装细节、证书、端口、侧载排错 → [`docs/addin.md`](docs/addin.md)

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

拖拽启动只收图片，其它文件跳过并提示数量。PPT 导入只写 JPEG —— 卡里若是 `100_0128.CR2` 这种命名，会自动改用 `.jpg`，不会出现「扩展名是 raw、内容是 JPEG」的假文件。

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
├── addin/          # PowerPoint 加载项：manifest、任务窗格、图标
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
<summary><b>PowerPoint 里没看到「相机照片工具」按钮？</b></summary>

① 程序是否在运行（面板显示「本地服务没有响应」就是没开）；② 是否**完全退出**过 PowerPoint（托盘里也要退）；③ 文件 → 选项 → 信任中心 → 受信任的加载项目录，确认 `%LOCALAPPDATA%\Microsoft\Office\16.0\Wef` 已信任。详见 [docs/addin.md](docs/addin.md)。
</details>

<details>
<summary><b>面板说「本地服务没有响应」？</b></summary>

后台服务没在跑，或者 8766 被别的程序占了。先打开 `camera-renamer.exe`：「设置 → PowerPoint 插件」里点「启动后台服务」，状态会变绿；被占用的话那里能看到原因，也可以换端口后重装一次清单。
</details>

<details>
<summary><b>没网还能用插件吗？</b></summary>

能，而且不需要预先联网。v2.1 起面板页面、图标、接口都编进了 exe，由本机 `127.0.0.1:8766` 派发——装好插件之后，断网也能从 PowerPoint 里点「导入到相机」。唯一要求是后台服务在跑，安装时已经写进开机启动。
</details>

<details>
<summary><b>支持 macOS / Linux 吗？</b></summary>

界面和逻辑跨平台，Linux 能跑（`cargo run`）；盘符枚举在 mac/Linux 走 `/Volumes`、`/media`。PowerPoint 插件只支持 Windows 桌面版。暂不承诺。
</details>

## 更新日志

- **v2.1.2** —— 侧载清单搬出 Office 的 `Wef` 缓存目录（放那里会被清掉，变成「登记还在、文件没了」）；设置页加 **诊断**（逐项列出登记 / 清单 / Wef 缓存 / 策略）和 **清缓存并重装**
- **v2.1.1** —— 修复「装完在 PowerPoint 里看不到按钮」：补上 Office 侧载表登记（`HKCU\...\Wef\Developer`），并让程序启动时自动补登记
- **v2.1** —— PPT 插件改成完全离线：面板与图标编进 exe，由 `127.0.0.1` 派发；后台服务独立常驻（约 6 MB）并随 Windows 启动，关窗口不断连；设置页里可启动 / 停止 / 重启后台服务
- **v2.0** —— Rust 重写（egui + 4 个 crate）；主页收敛成「选照片 → 确认 → 写卡」；新增 PowerPoint 插件与 `ccr import-ppt`；单文件 exe
- **v1.6** —— 文件夹拖到图标即可一键「排序 → 改名 → 导入相机」；新增 `test_quick.py`
- **v1.5** —— 名称自然排序修复；相机识别 + 直接导入；每页滚动区、固定底栏
- **v1.4** —— 去掉独立分隔符，改为写入前缀；新增「从示例文件识别」
- **v1.3** —— 设置持久化到用户目录
- **v1.2** —— 新增「批量替换内容」页
- **v1.1** —— 输出模式、冲突策略、原地重命名两阶段改名
- **v1.0** —— 文件列表、命名规则、复制到新目录

## 致谢

- 界面基于 [egui](https://github.com/emilk/egui) / [eframe](https://github.com/emilk/egui/tree/master/crates/eframe)
- 本地服务基于 [tiny_http](https://github.com/tiny-http/tiny-http) + [rustls](https://github.com/rustls/rustls)
- 图片转码基于 [image](https://github.com/image-rs/image)
- 字体为 [OPPO Sans 4.0](https://open.oppomobile.com/)，免费商用，版权归 OPPO 广东移动通信有限公司所有
- v1.x 的界面思路来自 [PySide6-Fluent-Widgets](https://github.com/zhiyiYo/PyQt-Fluent-Widgets)

## 许可

[MIT](LICENSE) © yelina123
