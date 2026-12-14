# PokéLife Mac 打包与安装

Mac 试玩版将 Windows x64 桌宠、Wine 和仓库自带的 151 只 2D 素材封装到 `PokeLife.app`。当前流程在 Apple 芯片 Mac 上用 Rosetta 和 Wine 11.23 验证过。已有压缩包可以直接跳到[安装与升级](#安装与升级)。

## 从源码更新 Mac 包

先准备 Rust 和 rustup、LLVM MinGW、Python 3.10+ 及一个可用的 Mac 试玩包。下面复用已安装版的启动器、应用信息和 Wine 运行环境，游戏程序与素材均取自当前工作区。首次在另一台机器打包时，可以先解压一份已验证的 Mac 试玩包，把下面的 `template` 改成它的路径。旧包若缺少字体设置或运行环境，应先换用完整的模板。

在仓库根目录打开终端。确保 `cargo`、`rustup`、`x86_64-w64-mingw32-clang`、`llvm-windres`、`llvm-ar` 在 PATH 中。Apple 芯片机器可用 `arch -x86_64 /usr/bin/true` 检查 Rosetta。首次准备交叉编译目标时运行 `rustup target add x86_64-pc-windows-gnullvm`。

### 1. 编译和检查

确认当前提交与本地改动。压缩包名中的提交号标识源码基线，本地未提交的改动也会参与构建。Mac 中文显示依赖 [画布字体](../src/native/paint.rs) 和 [输入控件字体](../src/native/views.rs) 共用 `ui_font_face()`，并由启动器指定 `POKELIFE_UI_FONT='Heiti SC'`。如果刚拉取的源码还在直接使用微软雅黑，先恢复这两处适配。

下面两个命令块在同一个终端中依次运行，任一步报错时先处理该错误。

```bash
git status --short
git log -1 --oneline
template="$HOME/Applications/PokeLife.app"
target=x86_64-pc-windows-gnullvm
export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$PWD/target}"
export CARGO_TARGET_X86_64_PC_WINDOWS_GNULLVM_LINKER="$(command -v x86_64-w64-mingw32-clang)"
cargo fmt --all -- --check
cargo test --locked
cargo build --locked --release --target "$target"
exe="$CARGO_TARGET_DIR/$target/release/pokelife-probe.exe"
file "$exe"
```

`file` 应显示 `PE32+` 和 `x86-64`。在 Mac 上运行的单元测试覆盖养成和存档，窗口交互还需在 Wine 下检查。

### 2. 组装应用并校验压缩包

这段命令在独立目录里构建。它只取模板里的启动器、Info.plist 和 Wine，避免把旧游戏和个人存档放进新包。素材校验调用项目的 [package_pixels.py](../tools/package_pixels.py)，核对压缩包 SHA-256、151 个物种及 1,661 个文件。

```bash
(
  set -eu
  test -f "$exe"
  base="$template/Contents"
  test -x "$base/Resources/Runtime/Wine Devel.app/Contents/Resources/wine/bin/wine"
  grep -q 'POKELIFE_UI_FONT' "$base/MacOS/PokeLife"
  grep -q 'POKELIFE_UI_FONT' src/native/paint.rs
  grep -q 'paint::ui_font_face' src/native/views.rs
  mkdir -p bin
  stage="$(mktemp -d "$PWD/bin/mac-build.XXXXXX")"
  app="$stage/PokeLife.app"
  game="$app/Contents/Resources/Game"
  mkdir -p "$app/Contents/MacOS" "$game"
  install -m 755 "$base/MacOS/PokeLife" "$app/Contents/MacOS/PokeLife"
  install -m 644 "$base/Info.plist" "$app/Contents/Info.plist"
  plutil -replace CFBundleVersion -string "$(git rev-list --count HEAD)" "$app/Contents/Info.plist"
  plutil -lint "$app/Contents/Info.plist"
  ditto "$base/Resources/Runtime" "$app/Contents/Resources/Runtime"
  install -m 644 "$exe" "$game/pokelife.exe"
  PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=tools python3 -c 'from package_pixels import bundled_archive; print(bundled_archive())'
  ditto -x -k assets/PokeLife-Assets-2D-151.zip "$game"
  PYTHONDONTWRITEBYTECODE=1 PYTHONPATH=tools python3 -c 'from package_pixels import check_pixels, Path; import sys; check_pixels(Path(sys.argv[1]))' "$game"
  archive="$stage/PokeLife-macOS-$(git rev-parse --short HEAD).zip"
  ditto -c -k --norsrc --keepParent "$app" "$archive"
  unzip -tq "$archive"
  unzip -p "$archive" PokeLife.app/Contents/Resources/Game/pokelife.exe | cmp - "$exe"
  printf '打包完成 %s\n' "$archive"
)
```

在最后输出的 `bin/mac-build.XXXXXX/` 下取出 ZIP 和应用。以 `b81a0d3` 版为例，压缩包约 394 MB，解压后约 1.8 GB。启动器应先切换到 `Contents/Resources/Game`，然后用包内 Wine 执行 `pokelife.exe --play`，这样从 Finder 打开也能找到 `private_assets/hd`。

## 安装与升级

1. 在桌宠的托盘菜单中选「退出」。关闭状态窗后桌宠可能仍在运行。首次安装可以跳过备份。
2. 在 Finder 用 `⌘⇧G` 前往 `~/Library/Application Support/PokeLife/`，把整个 `Data` 复制到单独的备份目录。这里包括主档、自动备份、设置和自装资源包。新版第一次启动会迁移旧档，例如 `b81a0d3` 把第 3 版存档升级为第 9 版。需要回退时，先退出程序并保留当前数据，再配套使用升级前的应用和备份。
3. 解压 ZIP，将 `PokeLife.app` 放入 `~/Applications/`。升级时把旧应用另存到备份目录。双击新应用或执行 `open "$HOME/Applications/PokeLife.app"`。首次启动需要初始化 Wine。
4. 打开「状态」，核对名字、物种、宠物数量和中文显示。旧档里的宠物会继续使用原有编号。若已有宠物却看不到，先检查「显示 / 隐藏」「找回宠物」、专注模式和可见数量。

## 常见问题

| 现象 | 检查方法 |
|---|---|
| 中文变成方框，标题栏却正常 | 检查包内 `Contents/MacOS/PokeLife` 是否导出了 `POKELIFE_UI_FONT='Heiti SC'`，并确认重新编译的程序读取该变量。 |
| 出现代用外观 | 在应用上右键「显示包内容」，确认 `Contents/Resources/Game/private_assets/hd/ditto/pixel/idle.plf` 等文件存在。旧启动器若切换到源码目录，那里残留的素材目录可能会优先加载。 |
| 点击喂食、抚摸或洗澡没有动画 | 等快捷菜单完全展开，在同一按钮上按下并松开。点「状态」查看回应。熟睡时这三项照顾都会被拒绝，醒来后再试。清醒且愿意进食时，快捷喂食会先在旁边放下基础口粮。 |
| 点击「状态」也没打开窗口 | 试右键宠物选「状态」，检查窗口是否已打开。若两种方式都失败，查看 `~/Library/Application Support/PokeLife/launch.log` 末尾的错误。 |

程序把 Wine 环境放在 `~/Library/Application Support/PokeLife/Wine`，通过 `POKELIFE_DATA_DIR` 将存档指到同级的 `Data`。分享安装包只需发送上面生成的 ZIP。
