<div align="center">

<img src="docs/images/banner.png" width="100%" alt="相机照片工具">

# 相机照片工具

**把照片导进相机，不该是一件手工活。**

拖一个文件夹到程序图标上，它自己排序、接续编号、写进存储卡 —— 全程只点一次「确认」。

[![Windows](https://img.shields.io/badge/Windows-10%20%2F%2011-0078D4?logo=windows&logoColor=white)](https://github.com/yelina123/camera-renamer/releases/latest)
[![Python](https://img.shields.io/badge/Python-3.12-3776AB?logo=python&logoColor=white)](https://www.python.org/)
[![PySide6](https://img.shields.io/badge/UI-PySide6%20%2B%20Fluent-41CD52?logo=qt&logoColor=white)](https://github.com/zhiyiYo/PyQt-Fluent-Widgets)
[![Release](https://img.shields.io/github/v/release/yelina123/camera-renamer?color=0f9faa&label=release)](https://github.com/yelina123/camera-renamer/releases)
[![Downloads](https://img.shields.io/github/downloads/yelina123/camera-renamer/total?color=0f9faa)](https://github.com/yelina123/camera-renamer/releases)
[![License](https://img.shields.io/badge/license-MIT-blue)](LICENSE)

[下载 Windows 版](https://github.com/yelina123/camera-renamer/releases/latest) · [功能](#功能) · [快速开始](#快速开始) · [常见问题](#常见问题)

</div>

---

## 它解决什么问题

相机不认「好看」的文件名，只认自己那套递增编号。于是每次导图都要重复一遍手工流程：先翻卡看最后一张是几号，再按顺序改名，再一个个复制进去，错一个号后面全乱。

这个工具把这段流程压成一件事：

- **自动认出相机** —— 扫到 `X:\DCIM\100MEDIA` 就读出最后一号，前缀、位数、扩展名一并填好
- **排序不会犯傻** —— `幻灯片 2` 老老实实排在 `幻灯片 10` 前面
- **一个动作到底** —— 从拖入文件到写进卡片，不再有中间「另存一份再自己拷」的环节

## 功能

| 能力 | 说明 |
| :-- | :-- |
| 🖱️ **拖拽启动** | 把整个照片文件夹拖到 `camera-renamer.exe` 图标上，自动跑完排序 → 改名 → 导入，只弹一次确认框 |
| 🔢 **自然排序** | 按数字大小而非字典序：`幻灯片 1 → 2 → 3 → 10 → 11`；也可按修改时间、文件大小排序 |
| 🏷️ **命名规则** | 前缀（`DSC_`、`100_` 直接写进去）、起始号、终止号、补零位数、固定后缀、强制扩展名 |
| 🔍 **从示例文件识别** | 挑一张相机里已有的照片，自动反解出前缀、位数和起始号 |
| 📷 **相机识别** | 自动定位 `DCIM/100MEDIA`、`100CANON`、`100MSDCF` 等目录，读出最后一号并接续 |
| 💾 **三种输出** | 复制到新目录（默认，原文件不动）/ 原地重命名 / 直接导入相机 |
| 🔄 **批量替换内容** | 保留旧文件名、只换内容；左右两栏各自排序后一一对应 |
| 🖥️ **高分屏友好** | 4K + 150% 缩放下窗口可自由拉伸，每页独立滚动，按钮永不被挤出屏幕 |
| ⚙️ **设置记忆** | 前缀、目录、备份开关、窗口大小自动保存，下次打开还是上次的样子 |

## 一键导入

这是 v1.6 的主打功能，也是日常最省事的用法。

1. 插上相机存储卡
2. 在文件资源管理器里，把装照片的**整个文件夹**拖到 `camera-renamer.exe` 图标上松手
3. 程序启动后直接读卡、排序、接编号，弹出唯一一个确认框
4. 点「确认导入」，写完卡片自己退出

<p align="center">
<img src="docs/images/quick-confirm.png" width="440" alt="导入确认框">
</p>

确认框里会写清楚：目标目录、相机里已有多少张、首尾文件名、同名文件怎么处理、编号是否会溢出位数。

**两条退路**，都不会让你卡住：

- 没插相机 / 没识别到卡 → 提示一句，自动打开主界面，文件已经加好，可以手工调规则
- 在确认框点「取消」 → 同样回主界面，文件已就位

卡里已有同名文件时**跳过不覆盖**；整个过程是**复制**，源文件原地不动。

## 界面

<table>
<tr>
<td width="50%"><img src="docs/images/files.png" alt="文件列表"><br><sub>文件列表：自然排序 + 实时预览新名字</sub></td>
<td width="50%"><img src="docs/images/rules.png" alt="命名规则"><br><sub>命名规则：前缀、起止号、补零、扩展名</sub></td>
</tr>
<tr>
<td><img src="docs/images/output-camera.png" alt="输出设置"><br><sub>输出：识别相机后自动接续编号</sub></td>
<td><img src="docs/images/replace.png" alt="批量替换"><br><sub>批量替换：旧名保留，内容换新</sub></td>
</tr>
</table>

## 快速开始

### 直接下载

到 [Releases](https://github.com/yelina123/camera-renamer/releases/latest) 下 `camera-renamer-windows-x64.zip`，解压后双击 `camera-renamer/camera-renamer.exe`。不需要装 Python，整个目录可以随便挪。

### 从源码运行

```bash
pip install PySide6 PySide6-Fluent-Widgets
python main.py
```

### 自己打包

```bash
pip install pyinstaller
python -m PyInstaller -w -n camera-renamer --noconfirm --add-data "assets/fonts;assets/fonts" main.py
```

产物在 `dist/camera-renamer/`。推到 GitHub 也会由 [`.github/workflows/build-windows.yml`](.github/workflows/build-windows.yml) 在 `windows-latest` 上自动构建并上传 artifact。

## 细节说明

### 相机目录规则

程序按这套约定找卡，兼容绝大多数卡片机和微单：

```text
E:\DCIM\100MEDIA\100_0128.jpeg
│    │    │      │   └── 扩展名（沿用相机已有的）
│    │    │      └────── 编号（自动接续）
│    │    └───────────── 前缀（100_ / DSC_ / _MG_ …）
│    └────────────────── 目录名（3 位数字 + 字母：100MEDIA / 100CANON / 100MSDCF / 100APPLE）
└──────────────────────── 盘符
```

一张卡上有多个 `DCIM` 子目录时，取「最近改动 + 文件最多」的那个。

### 支持的格式

`jpg` `jpeg` `jpe` `png` `heic` `heif` `tif` `tiff` `bmp` `gif` `webp`
`cr2` `cr3` `nef` `arw` `dng` `raf` `orf` `rw2` `pef` `srw`

拖拽启动时只收图片，其它文件跳过并在提示里标明数量。

### 目标重名怎么办

| 策略 | 行为 |
| :-- | :-- |
| 跳过（默认） | 已存在的目标文件不动，只写缺失的 |
| 覆盖 | 直接替换目标文件 |
| 中止并报错 | 一发现重名就停下，一个都不写 |

## 项目结构

```text
camera-renamer/
├── main.py                  # 全部界面与逻辑：文件页 / 规则页 / 输出页 / 替换页 / 设置页
├── assets/fonts/            # 内嵌 OPPO Sans
├── tests/
│   ├── test_logic.py        # 自然排序、相机识别、编号溢出
│   ├── test_gui.py          # 端到端：识别相机 → 自动编号 → 真实写盘校验
│   └── test_quick.py        # 拖拽启动：递归收集 → 排序 → 一键导入
├── docs/images/             # README 用图
└── .github/workflows/       # Windows 自动构建
```

## 测试

```bash
python tests/test_logic.py   # 纯逻辑，无需显示器
python tests/test_gui.py     # offscreen 下真实写盘并逐字节校验内容
python tests/test_quick.py   # 拖拽启动全流程（含取消、重复导入）
```

GUI 测试靠 `QT_QPA_PLATFORM=offscreen` 和 `CAMERA_TEST_ROOT` 环境变量模拟一张相机卡，不需要真插卡。

## 常见问题

<details>
<summary><b>插了卡还是提示「未检测到相机」？</b></summary>

先确认卡里已有 `DCIM` 目录，且子目录名是「3 位数字 + 字母」（`100MEDIA`、`100CANON`…）。相机第一次插电脑、或者卡是空的，可能还没有这个结构 —— 先用相机拍两张，或用相机格式化一次。
</details>

<details>
<summary><b>会不会把相机里原有的照片弄乱？</b></summary>

不会。程序只往卡里**新增**文件，不改也不删已有照片；默认遇到同名文件直接跳过。源文件同样是复制，不移动。
</details>

<details>
<summary><b>编号超过位数了怎么办？</b></summary>

确认框会提前警告。相机一般只认固定位数（`100_9999` 之后会绕回或拒绝），建议换一个 `10x` 目录，或调整前缀。
</details>

<details>
<summary><b>为什么高分屏下以前有按钮点不到？</b></summary>

旧版把整页塞进一个固定布局，窗口一矮底部控件就被挤没。现在每页内容独立滚动，执行按钮固定在底部栏，窗口最小可缩到 640×420，4K 下也能随便拉伸。
</details>

<details>
<summary><b>支持 macOS / Linux 吗？</b></summary>

代码用 Qt，理论上能跑，但相机扫描（盘符枚举）和打包流程只针对 Windows 做过，暂不承诺。
</details>

## 更新日志

- **v1.6** —— 文件夹拖到图标即可一键「排序 → 改名 → 导入相机」；主页与关于页说明更新；新增 `test_quick.py`
- **v1.5** —— 名称自然排序修复；相机识别 + 直接导入；每页滚动区、固定底栏、最小窗口 640×420、窗口尺寸记忆
- **v1.4** —— 去掉独立分隔符，改为写入前缀；新增「从示例文件识别」；设置页重排、控件间距与样式修正
- **v1.3** —— 设置持久化到用户目录；备份默认关闭、目录可自定义；一键恢复默认
- **v1.2** —— 新增「批量替换内容」页：保留旧名换内容，双栏排序对应
- **v1.1** —— 输出模式、冲突策略、原地重命名两阶段改名
- **v1.0** —— 文件列表、命名规则、复制到新目录

## 致谢

- 界面基于 [PySide6](https://www.qt.io/qt-for-python) 与 [PySide6-Fluent-Widgets](https://github.com/zhiyiYo/PyQt-Fluent-Widgets)
- 字体为 [OPPO Sans 4.0](https://open.oppomobile.com/)，免费商用，版权归 OPPO 广东移动通信有限公司所有

## 许可

[MIT](LICENSE) © yelina123
