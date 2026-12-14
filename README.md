# PokéLife

PokéLife 主要运行于 **Windows 10/11 x64**，并提供 Apple Silicon Mac 试玩版（Windows 版通过 Wine 和 Rosetta 运行）。伙伴会在桌面玩耍、结伴旅行，回来后留下手记和收藏。照顾记录、背包和存档保存在本机。

## 先选对版本

**当前 `main` 随源码提供初代 151 只的 [2D 素材包](assets/PokeLife-Assets-2D-151.zip)**，约 25 MB，解压约 1 GB。包含八向像素动作、图鉴和领养立绘、角色清单与署名。无需另找素材索引或安装 3D 工具。游戏运行时不联网下载素材。

| 使用方式 | 操作 |
| --- | --- |
| Windows 成品 `PokeLife-Windows.zip` | 整包解压，双击 `Play-PokeLife.cmd`。保留脚本旁的 `private_assets` |
| GitHub Actions 构建包 | 打开 [Build and package 工作流](https://github.com/AZenking/Pok-Life/actions/workflows/build-and-package.yml)，下载最近一次成功运行中的 Windows 或 Apple Silicon Mac artifact；artifact 内含可分发 ZIP。构建 artifact 保留 30 天 |
| GitHub Release 成品 | 从 [Releases](https://github.com/AZenking/Pok-Life/releases) 下载正式版本 ZIP。推送 `v*` 标签后，Actions 会自动构建并上传 Windows 和 Mac 包 |
| GitHub 下载源码或 `git clone` | 在 Windows 安装 Rust 工具链和 Python 3.10+，双击项目根目录的 `Play-PokeLife.cmd`。首次运行自动解压素材，再编译启动 |
| 自行打包 Windows 版 | 在源码根目录执行 `python tools/package_windows.py`，直接得到含 151 只素材的 `bin/PokeLife-Windows.zip` |
| Mac Apple Silicon 试玩版 | 解压 `PokeLife-macOS-<提交号>.zip`，将 `PokeLife.app` 放进个人「应用程序」目录。需要 macOS 12+ 和 Rosetta。安装与更新见 [Mac 打包与安装](docs/macOS打包与安装.md) |
| 已有早期版本 | 更新源码并重新编译。旧程序可能要求同时安装立体模型，无法单独识别 2D 素材 |

仓库根目录的 `PokeLife_开发准备包.zip`、`Preview-Eevee.cmd` 和 `tools/prepare_eevee.py` 属于早期预研或单角色测试。请使用当前源码根目录的启动脚本。

### 获取 Mac 试玩版

Mac 包由 GitHub Actions 的 Apple Silicon runner 构建。它将 Windows x64 桌宠、Wine、启动器、应用图标和仓库自带的 151 只素材放进同一个 `.app`。Mac 上运行时需要 Rosetta；直接在 macOS 上运行默认的 `cargo build` 只会得到命令行入口。

日常构建会在 Actions 运行页提供 Windows 和 Mac 两个可下载 artifact，保留 30 天。创建并推送 `v` 开头的版本标签后，工作流还会把两种 ZIP 发布到 GitHub Releases，供团队长期下载。Mac 安装步骤、首次打开提示、更新和存档备份方式见 [Mac 打包与安装](docs/macOS打包与安装.md)。

需要在本机重建 Mac 包时，必须使用 Apple 芯片 Mac、Swift/Xcode Command Line Tools、Rust、Python 3.10+，以及固定版本的 Wine 和 LLVM-MinGW。完整命令见 [Mac 打包与安装](docs/macOS打包与安装.md)。只需解压素材到源码目录时，可运行 `python3 tools/package_pixels.py --install`。

### 素材安装与排查

`--install` 会校验仓库内压缩包的 SHA-256 和解压后的文件。已有 `private_assets/hd` 时只检查，不覆盖。若旧目录不完整，先将它移到其他位置备份，再运行安装命令。也可以手动安装。

退出桌宠，解压素材包，将 `private_assets` 放在项目或程序的根目录，避免多套一层压缩包名。以杰尼龟为例，目录应如下。

```text
Play-PokeLife.cmd
bin/pokelife.exe                  （Windows 成品包）
private_assets/hd/squirtle/
  asset.json
  card.plf
  pixel/
    source.json
    idle.plf
    walk.plf
    ...                           （共 8 个动作文件）
```

重新启动即可沿用原存档。Windows 依次查找当前工作目录、可执行文件所在目录、其上一级目录中的 `private_assets`，使用第一个存在的目录。若仍是代用外观，请检查是否有空目录挡住了正确的素材。`POKELIFE_DATA_DIR` 只指定存档等个人数据的位置。

### 可选的素材重建

仅在需要自己重新制作整套 2D 素材时，才需另行准备自己有权使用的 `素材索引.csv` 和对应原始文件。只有 CSV 无法生成图片。下面假设在源码根目录执行，索引所在目录保留了 `2D多动作-PNG` 和 `HOME-3D静态-PNG` 两个子目录。按实际位置修改索引路径。Mac 上将 `python` 换成 `python3`。

```sh
python -m pip install numpy pillow
python tools/bake_steps.py "宝可梦高清素材/素材索引.csv" private_assets/hd
python tools/package_pixels.py --check
python tools/package_pixels.py
```

生成 2D 版无需 OpenGL 或 3D 模型。只想先试御三家，可以在 `bake_steps.py` 命令末尾加 `--ids 1 4 7`。后两条命令针对整套 151 只，分别检查 1,661 个文件和生成 `bin/PokeLife-Assets-2D-151.zip`。检查失败时请补齐提示中的文件。已有完整素材目录时可直接执行后两条命令。

### 在 Windows 从源码启动

安装 Rust 工具链和 Python 3.10+ 后在源码根目录运行。`Play-PokeLife.cmd` 优先启动已有的 `bin/pokelife.exe`，拉取新代码后可用下列命令确保运行当前源码。

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'pokelife-build'
python tools/package_pixels.py --install
cargo run --release --locked -- --play
```

## 自主生活

程序只在本地运行。伙伴会把照顾发生的时间归入凌晨、上午、午后和晚上四个时段，结合体力、心情、天气和性格选择休息、活动、梳理或饮水。常互动的时段更愿意活动。反复到达的桌面区域也会成为偏爱的落脚点。点「状态 → 个性档案」查看变化。记忆只保存九个相对区域的计数。

同屏伙伴可以主动找对方传球或一起歇脚。关闭「主动靠近鼠标」后，伙伴仍可自行探索和结伴。移动窗口有机会吸引好奇的伙伴。

## 桌面探索

右键点伙伴，可以直接试下列动作。它们也会在伙伴清醒、有体力、吃饱且没有在忙时自行发生。

- **玩桌面图标**。露出几个桌面图标，伙伴会借走一个，搓圆、踢出、追上再归还。图案借出时会被临时遮住，归还或取消后恢复。遮罩允许点击穿透，文件和桌面排列保持原样。Mac 首次手动玩时需允许 Finder 自动化，按文件类型取系统图标，原位置显示星标。
- **爬窗 / 飞上窗沿**。还原一个普通窗口，顶部留约 110 像素，底部也要在屏幕内。伙伴会先到窗底，再按窗高架梯子或抛绳。伊布逐步爬，百变怪一伸一缩往上挪，能飞的伙伴沿弧线飞上窗沿。窗口被移走或收起时会放弃攀爬。
- **停止玩耍**。按 Esc、右键选「收起玩具」、开始照顾或切进专注模式。右键「关闭自主桌面玩耍」可以只保留手动触发，重启也会记住。道具图层不接收点击。完成的小游戏会写进日记。

清醒、体力充足的宠物会在当前显示器的工作区内散步、停下张望，也可能跳上可见的应用窗沿。拖动应用可以带着停在上面的宠物一起移动；收起窗口，宠物就会落下。两只宠物各自选路。清醒的宠物走到彼此身边会停下打招呼，小屋能看到最熟悉的朋友，日记会记下对方的名字。窗沿感知只使用窗口外框、可见性和遮挡关系。

新存档默认可在整屏活动。旧设置保留原来的水平活动半径，可在「设置 → 活动范围」切到「整屏」。饿了的宠物会自己走向基础口粮。树果用光、家里尚未备好行囊时，完成一次桌面探索可拾回一颗树果，每个本地日限一次。

蓝图分项进度和待验收项目见[蓝图实现进度](docs/蓝图实现进度.md)。

## 开始玩

1. 解压 Windows 版，双击 `Play-PokeLife.cmd`。新档从妙蛙种子、小火龙、杰尼龟中任选一只，也可以选随机蛋。没有对应素材时会显示原创代用外观，安装同名角色包后自动使用包内外观。
2. 输入宠物名并确认。初始蛋立即破壳，两种开局都附赠三颗树果。右击宠物打开互动菜单，或从任务栏通知区域的 PokéLife 图标打开状态、设置和退出。
3. 悬停时，清醒的宠物会显示「喂食、抚摸、洗澡、状态」，睡着时显示「唤醒、状态」。唤醒后两分钟内不会自动睡回去，体力维持原值。按住左键约 0.3 秒再拖动，睡着也能挪位置。快速来回轻扫仍可抚摸。快捷喂食使用常备口粮，吃完前可以取消。移开鼠标或按 Esc 可收起菜单。桌面上的便便可以直接点掉。
4. 点「准备行囊」，可从现有库存装 1～3 份同种食物，或用常备口粮制作并装入 1～3 份朴素便当。更换或撤回会退还原有份数。也可在小屋或背包单独制作料理。
5. 每只伙伴都有自己的行囊。伊布外出后，切到百变怪仍可以准备行囊。它们各自决定出发时间，旅时按食物份数和类型随机浮动，也可能结伴出发。结伴只用发起者的食物，同行者的预备食物会退回背包。「管理行囊 → 送它出门」只送当前伙伴独行。归来后各自休息 30 分钟，期间可以提前装包。关掉程序后，已出发的伙伴仍按各自的计划归来。
6. 到「日记 → 旅行手记」读每只伙伴的经历，到「日记 → 探索收藏」翻看全家带回的物品、初见日期、累计数量和最佳品质。点同一按钮可回到生活日记。品质用于比较收藏，背包同种物品合并使用。物品卖掉后收藏记录仍在。在「背包 → 物品手册」可以喂食、制作、收藏、摆进展示柜，或选择伙伴使用成长材料。在「背包 → 收购摊」卖出多余的纪念品，再用零钱购买树果和草地种子。

## 小屋和旅行蛋

每趟有 15% 的机会额外带回一枚蛋，五次落空后第六次必得。同行伙伴共享一次抽取。点「小屋 → 孵蛋屋」可以查看来源、保底进度和孵化倒计时。旅行归来十分钟后就能给新伙伴起名，关掉程序期间也照常计时。蛋窝上限三枚，每枚都占用一个家庭名额（共八个）。满位时停止抽取，已有的保底进度会保留。

初始蛋和旅行蛋都按常见 60%（绿毛虫、波波、小拉达）、御三家 30%、特别 10%（伊布和已安装的百变怪）抽取。同一档位的可用物种机会相等。旧存档可直接参与旅行捡蛋。

## 自主探索和陪伴

- 吃饱且精神好的宠物会跑动、沿边缘攀爬或靠近鼠标，在鼠标附近停下。设置里可以单独关闭靠近鼠标、桌宠置顶和表情气泡。玩桌面图标时还会临时读取可见图标的位置和外观。
- 「状态 → 个性档案」显示十项个性、偏爱的玩具和旅行次数。常吃的食物、常去的地方和主人长期照顾形成的信任会影响后续选择。
- 「小屋 → 日常照顾」可选床铺、食盆、水碗、浴缸、盆栽、皮球和铃铛。回小屋短休约 45 秒，期间可点「回到桌面」。用「布置」交换床铺和浴缸的位置，或挂起旅途纪念品。
- 「小屋 → 邀请伙伴」可以一起玩球、休息或送一颗树果。同屏伙伴会靠近传球。发生争执后可主动和好。普通互动后彼此休息一分钟。
- 右键宠物，选「选择料理 / 备餐」里的拖放选项，把食物拖到附近再松开。距离过远、超出活动范围、等待超过 30 秒或按 Esc 都会收回食物，吃完才扣库存。
- 快捷菜单的洗澡会自动完成。想亲手帮忙，可右键选「手动洗澡」，按住左键来回搓洗，冲净后再来回擦干。60 秒内未完成会取消。设置里可切换清洁更强的泡泡皂和能改善心情的草本皂。

## 界面与地区主题

状态窗顶部有六个标签页：状态、小屋、背包、日记、图鉴和设置，切换时窗口位置保持不变。

- 小屋会按宠物当前的状态画出床、食盆、玩具、盆栽和展示柜。所有纪念品都会摆上展示柜，「展示柜」切换重点展示的那件，宠物看到后会写一条回忆日记。
- 背包列出口粮、树果和纪念品的数量与说明，并显示行囊状态。
- 日记把普通记录排成卡片，明信片单独画成信纸。滚动鼠标滚轮可以翻页。
- 图鉴显示收集进度、编号、首次相遇的日期和地点。未发现的物种只显示剪影。
- 日期和时间都按本机时区显示。

界面配色和页眉风景由地区主题决定，内置常磐森林、橘子群岛、月见山之夜和雪峰市四套，在设置里切换。可以在数据目录的 `themes` 下添加自己的主题，用 `pokelife.exe --ui-preview 目录` 预览全部页面。[主题格式](docs/主题.md)

## 可选的立体动作与完整素材库

在项目根目录运行下列命令可从本地索引生成初代 151 个物种的动画和立绘。生成阶段需要支持 OpenGL 3.3 的显卡。桌宠启动后只读生成好的帧，无需 Python。素材和存档互相独立，含立体模型动作的完整目录约占 6.3 GB，仓库和默认程序包仅提供其中的 2D 动作和立绘。

```powershell
python -m pip install numpy scipy pillow opencv-python-headless moderngl glcontext
python tools/bake_hd.py ".\宝可梦高清素材\素材索引.csv" private_assets/hd
```

- 索引需和原始素材目录放在一起。使用 `--ids 92 93 94 --force` 可以只重做指定编号。生成完重启桌宠，缺包时继续用现有角色包或内置外观。
- 桌宠默认使用素材包里的 [SpriteCollab](https://github.com/PMDCollab/SpriteCollab) 2D 动作。同一物种两套动作都可用时，右键可切换立体或八向像素动作，偏好按物种保存。只装了 2D 版时，即使旧存档曾选立体动作，也会使用 2D。领养卡和图鉴继续用 HOME 图。
- 像素版从本地动画表读取原始像素和帧时长，使用 Scale2x 处理斜线，再按最近邻方式缩放。标准大小以正面待机约 72 像素为基准，保留各自的长宽比。原画分辨率因物种和动作而异。每只的来源、署名和所用动作记录在 `pixel/source.json`。
- 初代 151 只均有八方向待机、散步、跳跃和单方向睡眠。跑步复用步行帧，按实际位移调整步频。没有专用进食和醒来动作时，用待机、睡姿和小幅位移补过渡。只更新像素版可运行 `python tools/bake_steps.py "索引路径" private_assets/hd`，可追加 `--ids 7 8`。
- 立体版主要使用 GLB 骨骼模型。杰尼龟和卡咪龟使用高清动图的脸部贴图与补建的八向骨架，另有 47 个物种保留动态 WebP 和左右镜像。耿鬼正面待机也使用动态 WebP。生成脚本在 `tools/bake_hd.py`、`tools/turtle_rig.py`。
- 桌面移动按经过的时间计算速度和加减速。远处的窗沿会先走近再起跳，移动目标和暂停恢复均有单步距离上限。
- 完整生成后可用 `cargo test --locked --release all_hd_assets -- --ignored` 检查所有物种的立绘和动作解码。

### 素材来源

八向动作来自 [SpriteCollab](https://github.com/PMDCollab/SpriteCollab)，立绘来自 [PokeAPI sprites](https://github.com/PokeAPI/sprites) 的 HOME 图。每只的 `pixel/source.json` 保留原始动作来源、作者记录和动作映射，`asset.json` 的 `card` 字段记录立绘来源。素材权利归相应权利人所有。仓库未附带原始模型、素材缓存或玩家存档。

## 备份和资源包

存档版本 10 支持同时进行多趟旅行。打开旧档时会保留在途队伍、返程时间和已抽取的收获。旧行囊优先归给已指定的伙伴，没有指定时归给第一只伙伴。升级前建议先导出备份，旧版程序无法读取新版存档。

个人资料保存在 `%LOCALAPPDATA%\PokeLife`。如需独立试玩档，可先设置 `POKELIFE_DATA_DIR` 再启动。设置里的「导出备份」会在数据目录写入带时间戳的 JSON。更换或移除程序目录之后，个人资料仍可从数据目录读取。

退出 PokéLife 后可以使用下面的命令导出或导入。导入与正常保存走同一套版本校验和备份流程。

```powershell
.\bin\pokelife.exe --backup .\我的备份.json
.\bin\pokelife.exe --restore .\我的备份.json
```

数据包需放到个人数据目录的 `packs`。重新启动后可在领养界面选择已经通过校验的物种。内置露芽的进化与图鉴流程可直接试玩。[数据包格式](docs/资源包.md)

安装百变怪资源包后，先完成首次领养，再从「状态 → 领养」选百变怪。伊布动画也准备好后，右键百变怪可以「变成伊布」。约 30 秒后恢复原形，也可以在同一菜单手动恢复。[百变怪素材安装与验收](docs/百变怪安装与验收.md)

## 构建和验收

在 Windows 打开项目根目录。若路径含中文且所用链接器处理失败，可把构建目录设在临时目录。

```powershell
$env:CARGO_TARGET_DIR = Join-Path $env:TEMP 'pokelife-build'
cargo test --locked
cargo build --release --locked
& (Join-Path $env:CARGO_TARGET_DIR 'release/pokelife-probe.exe') --play
```

打包命令会重新编译当前源码。两种产物分别写入 `bin` 目录，互不覆盖。两者都不含存档。默认使用仓库中已校验的 2D 包，缺失或损坏时会停止。可选参数 `--with-pixels` 改用本机生成的整套 2D 素材。

```powershell
# 默认包 PokeLife-Windows.zip，直接包含仓库提供的 151 只素材
python tools/package_windows.py

# 含本机素材的 PokeLife-Windows-2D-151.zip，缺素材时会停止
python tools/package_windows.py --with-pixels
```

### 历史预研与联调（仅源码）

原有两帧预研入口仍然可用。运行 `Preview-Eevee.cmd --interact` 可按 90 秒交互模式复核身体点击。直接运行 `pokelife.exe --actions 3` 可以依次查看待机、行走、睡眠、进食和醒来，缩放参数也可用 2 和 4。性能脚本可记录静止、走动、睡眠和隐藏四种场景。[A 线验收记录](research/A线交付与验收.md)

任务边界与 B 线资料见 [AB 双线任务单](AB双线开发任务.md) 和 [A 线交接样例](docs/examples/A线交接.md)。

### B 线联调试玩（仅伊布和百变怪）

在项目根目录打开 PowerShell。安装 Pillow 后，下面的命令准备当前锁定版本的两套素材并创建独立试玩档。已有试玩档可直接设置同一个数据目录并启动。完成开局后，再从状态页领养伊布和百变怪。用真实鼠标右键百变怪即可开始验收。

```powershell
$env:POKELIFE_DATA_DIR = Join-Path $env:LOCALAPPDATA ("Pokelife-review-" + [guid]::NewGuid())
python tools/prepare_eevee.py
python tools/prepare_ditto.py $env:POKELIFE_DATA_DIR
.\Play-PokeLife.cmd
```

逐项结果、素材登记和重开恢复步骤见 [B 线联调与验收](docs/B线联调与验收.md)。
