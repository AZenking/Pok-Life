# PokéLife Mac 打包与安装

Mac 试玩版将 Windows x64 桌宠、Wine、原项目图标、桌面辅助程序和仓库自带的 151 只 2D 素材封装到 `PokeLife.app`。GitHub Actions 使用 Apple Silicon `macos-15` runner 构建。运行需要 Apple 芯片和 Rosetta；存档保存在 `~/Library/Application Support/PokeLife/Data`。

桌面辅助程序读取可见窗口边界，并在手动玩桌面图标时通过 Finder 查询图标位置和文件类型。它不会打开或修改文件。首次使用「玩桌面图标」时，macOS 会请求 Finder 自动化权限。

## 从 GitHub 下载

打开仓库的 [Build and package 工作流](https://github.com/AZenking/Pok-Life/actions/workflows/build-and-package.yml)，进入最近一次成功运行，在 Artifacts 下载 `PokeLife-macOS-Apple-Silicon`。解开 Actions 下载包后，再解压里面的 `PokeLife-macOS-<提交号>.zip`。Windows 用户可以从同一运行下载 `PokeLife-Windows`。Actions artifact 保留 30 天。

正式版本随 `v*` 标签发布到 [GitHub Releases](https://github.com/AZenking/Pok-Life/releases)，Release 页面上的 ZIP 可直接解压使用，不必再解开 Actions artifact 外层。

## 在本机重建 Mac 包

需要 Apple 芯片 Mac、Xcode Command Line Tools（含 Swift）、Rust stable、Python 3.10+，以及固定版本的 Wine 和 LLVM-MinGW：

- [Wine Devel 11.23 x64](https://github.com/Gcenx/macOS_Wine_builds/releases/tag/11.23)，SHA-256：`65b8b5c9a3efce2c9048e3f1210d2e16800266fd641b4ed608a74332fad23a40`。
- [llvm-mingw 20261202 UCRT macOS universal](https://github.com/mstorsjo/llvm-mingw/releases/tag/20261202)，SHA-256：`cbf33e0d169989c45f250c01e22f6db85471def1c53474a9b408419de2f2e4fa`。

解压两个工具包，将下面的路径改成实际位置，然后在仓库根目录执行：

```bash
target=x86_64-pc-windows-gnullvm
llvm="$HOME/Downloads/llvm-mingw-20261202-ucrt-macos-universal"
wine="$HOME/Downloads/Wine Devel.app"
rustup toolchain install stable --profile minimal
rustup target add "$target" --toolchain stable
python3 tools/package_pixels.py --install
export PATH="$llvm/bin:$PATH"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="$(command -v x86_64-w64-mingw32-clang)"
rustup run stable cargo build --locked --release --target "$target"
revision="$(git rev-parse --short HEAD)"
python3 tools/package_macos.py \
  --exe "target/$target/release/pokelife-probe.exe" \
  --wine-app "$wine" \
  --llvm-bin "$llvm/x86_64-w64-mingw32/bin" \
  --output-dir "bin/mac-build.$revision" \
  --revision "$revision"
```

脚本会交叉编译 Windows x64 桌宠、编译 ARM64 Swift 启动器和 Mac 桌面辅助程序，生成带版本图标的 `PokeLife.app` 与 ZIP，并校验素材、许可证和压缩包。Wine 中未使用的 Gecko、Mono 和 GStreamer 不会打入包内。

## 安装与升级

1. 退出桌宠。首次安装可跳过备份；升级前在 Finder 按 `⌘⇧G` 前往 `~/Library/Application Support/PokeLife/`，备份整个 `Data` 目录。
2. 解压 ZIP，将 `PokeLife.app` 放入 `~/Applications/`。升级时先把旧应用移到备份目录，再放入新版本。
3. 此试玩包尚未使用 Apple Developer ID 签名和公证。若首次打开被 macOS 拦截，到「系统设置 → 隐私与安全性」允许打开；若系统提示安装 Rosetta，请完成安装。
4. 首次手动选择「玩桌面图标」时，允许 PokéLife 自动化 Finder。之后可在「系统设置 → 隐私与安全性 → 自动化」检查此权限。
5. 打开「状态」，确认宠物数量、存档和中文显示。已有宠物却看不到时，检查「显示 / 隐藏」「找回宠物」、专注模式和可见数量。

## 常见问题

| 现象 | 检查方法 |
|---|---|
| 退出后菜单栏仍有 PokéLife 图标 | 图标由 Wine 转发 Windows 托盘图标。新版启动器在退出后清理空闲 Wine 进程；旧包若残留图标，请更新到新版后重新启动并正常退出。 |
| 菜单中文变成方框，主界面中文正常 | 主界面和 Windows 系统菜单使用不同字体路径。启动器设置 `POKELIFE_UI_FONT='Heiti SC'`，游戏程序会将它设为 Wine 的菜单字体。 |
| 找不到可爬的窗口 | 使用未全屏的普通窗口，露出窗底并在窗口上方留约 110 像素。确认包内有 `Contents/MacOS/Desktop` 辅助程序。 |
| 没有可玩的桌面图标 | 在桌面露出几个图标，右键宠物选「玩桌面图标」，并允许 Finder 自动化。Mac 按文件类型显示系统图标，缩略图和自定义图标可能不同；图标借出时原位置会显示星标，文件及排列不变。 |
| 点击喂食、抚摸或洗澡没有动画 | 等菜单展开后在同一按钮上按下并松开。睡着时先选「唤醒」；挪动睡着的宠物时，按住约 0.3 秒后拖动。 |
| 点击「状态」没有打开窗口 | 先检查窗口是否已打开；若仍失败，查看 `~/Library/Application Support/PokeLife/launch.log` 末尾的错误。 |
