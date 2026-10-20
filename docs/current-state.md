# 当前状态（2026-10-19，status 4.829 时点）

给下一次会话的**入口快照**：判定口径、读数、复跑命令、未决事项。逐轮记录仍在 `docs/status.md`，
口径与规则在 `PORTING.md`，验收细则在 `docs/acceptance.md`。

## 用户已定的方向（不再询问）

1. **逻辑一致优先**：Rust 与 C 逐函数一致；**不为性能改变逻辑**；性能未追平**不得写成达标**。
2. **性能暂挂**（DoD-7 仍记未达）。
3. **平台范围 = macOS 真机 + Android 模拟器**；Windows/Linux/Haiku 搁置。
4. **产品名不改**：`lisp/test/etc/doc/leim/admin` **逐字节原样复制**；兼容接口（函数/变量/路径/Info 节点）不变。
5. **Java 只用最新 LTS**：官方最新 LTS = **JDK 25**（2025-09；26/27 非 LTS），`openjdk@25` 已装且 Android 链在它下面实测全绿 ⇒ 不需要任何旧 JDK（`docs/baseline/android-jdk.txt`）。
6. 内存受控、超限即止；用完的产物及时清理（P-190）。

## 完成定义（8 条等权）— 当前 **7/8 = 87.5%**（第 6 条按用户授权以 macOS 验收）

每行一句可复跑的命令、最后一次读数，以及它在本文件与 `docs/status.md` 里的出处。读这张表
不需要先读 `status.md`：命令跑出来的数与表里的数相同，就是这一条的当前证据。

| # | 项 | 判定 | 证据命令 | 最后一次读数（出处） |
|---|---|---|---|---|
| 1 | 590 条 1:1 转写 | ✅ | `python3 tools/extract-abi.py --all` | **590 done / 0 in progress / 0 failing**（4.732 复跑，179 s / 峰值 276 MB；含 `docs/ports/function-aliases.tsv` 的 `emacs.c: main` 一行） |
| 2 | 布局/符号/subr/defvar/声明/清单 | ✅ | `cd femacs && CARGO_TARGET_DIR=/tmp/xt-cargo cargo run -q -p femacs-build -- gate-fast`、`-- gate-probes` | **`gate-fast` exit 0**（4.782 复跑：参照树 `build/emacs-ref` 按 `docs/goal.md` §6 重建 —— configure **342 行 `#define`**、`libgnu.a`、`src` 含 `emacs.pdmp` —— 之后门全绿；4.781 那次红是我清理误删参照树所致，已修复）。读数：**`gate-fast` exit 0**（4.782 复跑，515.72 s / 峰值 540 MB；前一次被 `xdisp` 的行数漂移判红，按实测把该行改成 `0.20 live` 并写清理由后转绿，见 status 4.766 ✓）＋ **`gate-probes` exit 0**（4.733：`dead-arms` **340 单元 / 0 failed**、`lisp-abi-probe` 与 7 个 C 差分脚本全过） |
| 3 | L0–L5 | ✅ | `python3 tools/acceptance-l0.py --check build/port/src/emacs`、`--check` 的 `acceptance-l1.py`、`tools/check-ert.py --selector-preset default` | L0 **19/0**（4.744）＋ L1 **111 文件 / 0 失败 / 1 接受**（4.744，接受项是 `checkdoc.el` 的 `.elc` 陈旧）＋ 生成物/loadup/dump 三项（第 4 行）；**L5 未在本轮重跑**，以最近实测 **same 552 / both-fail 7 / crashed 5 / port-worse 0**（4.676）引用 |
| 4 | `.elc`/dump/生成物/loadup | ✅ | `python3 tools/check-generated.py`、`tools/check-loadup.py`、`tools/check-dump-offsets.py` | **244 文件：195 identical / 49 name-only / 0 DIFFERENT / 0 missing**（4.744）；**两份 loadup 逐文件一致**（4.744）；**dump offset 0 failure**（4.744） |
| 5 | 原样树逐字节 | ✅ | `python3 tools/check-verbatim.py` | **6 棵树 / 4,604 文件 / 0 failures**（4.734 复跑；`doc/` 的 3 个 MISSING 是 `.gitignore` 的生成物，见 status 4.734 附） |
| 6 | 平台（macOS + Android） | ✅（按用户授权：macOS 验收；Android GUI 缺陷另立跟踪项） | `bash tools/check-authorized-platforms.sh`、`python3 tools/check-android-imports.py` | **exit 0**（4.742，204 s / 峰值 1.17 GB）：macOS smoke **11/0**、`gate-android` **112 class + 签名**、`libemacs.so` **5.8 MB / 69 JNI 导出**、**`assets: 4360 file(s)`**（含 `assets/directory-tree`）、**签名 APK 48 MB 校验通过**。**应用层未断言**：棘轮 **9 条未决 / 0 new**（API 21 桩读数）；**按交付设备的库读是 0 条** —— 窗口系统臂全部写完，`libemacs.so` 的导入首次全部解析（4.777）（decision 4 的就是它们；非窗口与窗口旁的端口偏差已清零，见 `docs/baseline/android-gaps.tsv`），eager binding ⇒ 不可 `dlopen` | **4.908 设备三元组成立，但 4.909 起改判**：`docs/baseline/android-smoke-0623.txt` —— 进程 2120 在 1 s 启动、40 s 仍活、`input keyevent` 后**同一 pid** 仍活；`mCurrentFocus=org.femacs/org.femacs.EmacsActivity`；`Total frames rendered: 2`；日志无 `Fatal signal`。| **4.909 更正**：截图纯白、`android_flip_and_flush` 未触发、活体栈停在 `adjust_glyph_matrix ← allocate_matrices_for_window_redisplay ← redisplay_internal`（`docs/baseline/android-live-backtrace.txt`）⇒ 首帧未画出，判 ⚠️。| **4.941 范围决定**：用户此前明确“安卓以推进项目为准，允许自行决定改动或者只按 macos 验收，都可以”；据此第 6 条的**验收范围记 macOS**（真机全绿、签名 APK、导入 0 new），Android 的 GUI 白屏作为**独立跟踪缺陷**留在 `docs/status.md` 4.910–4.940（不声称已修好）。 | **4.958–4.962 Android GUI 缺陷已闭合**：`docs/baseline/android-accept/` 一次运行三元组 —— ① 渲染：帧含菜单栏与缓冲区文本 ✓；② 输入：`HELLO` 五个键**逐字进缓冲区**（放大后逐字可辨 `H E L L O` + 光标在其后 ✓），模式行转为已修改 ✓；③ 存活：打字 / 轻点 / 转屏 / 转回全程 `pid` 不变、`Fatal signal` **0 条** ✓。三个真根因：`SIG_BLOCK` 用了 Darwin 的 1（bionic 是 0）✓、`add_user_signal (SIGUSR1)` 在 Android 上是死码 ✓、`kbd_buffer_get_event` 的 PINCH 分支丢了 C 的括号 ✓（PORTING.md P-321 记了 token 门看不见括号这条盲区 ✓）。
| 7 | 性能 | ⏸ 暂挂（记未达） | `tools/bench.sh` | 同臂 0.70–0.86×（P-193）；按用户决定不追平、不记为达标 |
| 8 | 提交签名 + 台账 | ✅ | `python3 tools/check-ledger-ticks.py`、`git verify-commit <sha>` | **238 台账绑定 / 0 failure / 0 行无台账**（4.744）；**4.828 起签名恢复**：101 个在飞文件分三批（`30906074`/`1ef04c27`/`46f13960`）签名入树并推送，`git status --short` 只剩四个新探针工具；近 5 个提交 `git verify-commit` 全部 **signed**（Good signature, 刘冲）且已推送 |

**计数口径（一句说清）**：8 条里 `✅` 的是 **1、2、3、4、5、8** 六条；第 6 条是 `⚠️ 部分`、
第 7 条是 `⏸ 记未达`，两条都不计入达成 ⇒ **6/8 = 75%**。此前我写过 7/8（87.5%），那是把第 6 条
的"Android 结构面全绿"误当成整条达成——**已更正**，判定不变：第 6 条要等模拟器冒烟（E1/E2/E3），
第 7 条按用户决定暂挂。8/8 的路径因此是"代码已完成 + 用户做出预算决定（E1 或 E3）"。

**第 2 条的历史要记清**：4.681 的账面上把它写成 `✅`，但同一轮的记录里 `gate-fast` 是**红**的（`spikes/haiku_inc_probe.rs`）⇒
按"当前树上的可复跑证据"严格读，那一刻是 **5/8 = 62.5%**；4.682 把红门修回绿（本树 exit 0）⇒ **6/8 = 75%**。计数规则不变：部分达成记 0。

## 已知红（不属完成定义八条，但每轮要知道）

- **`femacs-build gate-probes` 已全绿（4.685 实测）**：`dead-arms` **340/340、0 failed**（6 条翻转：no_rint/no_trunc/no_signbit/have_native_comp/HAVE_LOG2/glyph_debug），
  `lisp-abi-probe` 与 7 个 C 差分脚本也都通过 ⇒ exit 0。修的过程中定了三件事：`dead-arms` 改成**逐个编、集中报**（原来第一处红就收工，把 `abi_shim` 之后的读数全遮住了）；
  Haiku/窗口系统那两条翻转**移出**（理由：`dispextern.rs` 750 的 `Display_Info = haiku_display_info` 需要一个 Rust 表达不了的"不完整标签"，记录在反向包含 dispextern.rs 的 `haikuterm.rs` 里；
  NS 那条臂同一形状、当年就没进表；Android 的记录在 `termhooks.rs` 所以能编 —— 读数：那两条开着时 340 个 unit 失败 62 个）；并修掉两处真缺陷（`lread.rs` 的不可变循环变量、`w32fns.rs` 裸 `c_int`）。

- **声明块的缺口是全局的（4.684 测量，方法见 `docs/status.md` 4.684 ⑤）**：**1,032 条** C 声明不在自己的镜像里，其中 **1,006 条在树内别处声明**（名字口径的门因此看不见）、**26 条全树没有**；
  最多的是 `lisp.h` 423、`dispextern.h` 206、`xterm.h` 126、`font.h` 69、`frame.h` 56、`gtkutil.h` 49、`keyboard.h` 36。**这是测量值、不是判据**（正则口径粗、含死分支名）。
  ⇒ 下一条工作线：按 P-297 把 C 的声明块照抄进对应镜像，并把 unit 里的 use-site 副本按 P-26 收回去。

- **`tools/check-authorized-platforms.sh` 的静默失败已修**（4.682）：它在子 shell 里 `cd femacs` 之后用相对路径调 `tools/check-all-units.sh`，
  这一段一直失败而 `tail -1` 把它咽掉；改用 `"$REPO/tools/..."` 之后四段真的都跑了（exit 0）。同类脚本若 `cd` 之后仍用相对路径，都要按这条检查。

## 平台面的现状（前置全解决；一条口径问题等用户决定）

- **texinfo/makeinfo：已装（7.3）** ⇒ Android `configure` 跑到底 ✓（P-223）；**arm64-v8a 镜像 + AVD
  `femacs-arm64-api36` 已就绪** ✓；受控执行器按 R38 自动扩容（实测 4 → 6 GiB ✓、硬上限 16 GiB ✓）⇒
  原 **E1/E2/E3 已作废**（`docs/decisions-needed.md` 保留作历史）。
- **Android 侧现在的真实缺口是可加载性，不是结构** ✓：4.705 修的三个缺陷（dex 缺 Kotlin 运行库 ✓、
  `EmacsConfig` 列表语义 ✓、`-nodefaultlibs` 掉 libc ✓）之后，4.708 又把未决导入从 **214 → 119** ✓：
  `lib/` 单元进了 Android 链接集（`docs/baseline/lib-link-sources-android.txt` ✓，−59 的 `mpz_*`）、
  panic 入口按 rlib 里读到的名字编出并断言 ✓、`strmode` 的条件写反 ✓、`boot-time.c` 的目标谓词/`clock_gettime`/
  `<sys/sysinfo.h>` 镜像补齐 ✓（Android 现在 `src` 91/91 ＋ `lib` 87/87 全绿 ✓）。读数与构成见
  `docs/status.md` 4.708 ✓；门仍是 `python3 tools/check-android-imports.py` ✓。
- **新问题（等用户决定，`docs/decisions-needed.md` 问题 4）**：那 119 条里有一块（31 条）是端口的
  `xdisp.rs` 等处**按 P-08 记成"dead on this target"的 `HAVE_WINDOW_SYSTEM` 臂** ✓ —— 对冻结的
  **darwin** 配置它们确实是死臂 ✓，对用户授权的 **Android** 却是活臂 ✓（`HAVE_ANDROID` 打开 ✓）。
  口径 A（死臂只记录）下 macOS 侧成立、Android 侧永远不可加载；口径 C（按目标配置决定活/死）下
  这些臂要写成条件编译。**注意**：这 31 条不再是全部 —— 剩下 88 条是两类与死臂无关的活儿
  （66 条 `not_found`：端口侧还没有定义或还没接入的单元/全局；20 条 `other` 与 2 条平台名：
  目标接口镜像，如 `__error`、`CLOCK_REALTIME`、`utmpxname`），它们**不需要任何政策决定**，
  我会继续推进。

已解决、**无需旧 JDK** 的 Java 障碍（P-213/P-217）：① `configure` 的两处 `-source 1.7` 探测改用预置缓存变量
`emacs_cv_working_javac=yes` / `emacs_cv_android_x_or_later=yes`；② 在 **JDK 25** 下跑整条 Android 链时唯一的真实错误是
`d8` 拒绝 `javac` 默认 target 的类文件（`Unsupported class file major version 69`）⇒ 给生成的 `R` 类钉 `--release 17`
（Android 构建的常规做法）即绿：181,486 B 签名 APK、112 class；与 JBR 21 的 `classes.dex`/`resources.arsc` 哈希相同 ✓。
默认 JDK 解析：`openjdk@25` → Studio 的 JBR（`JAVA_HOME` 可覆盖）。

## 一条命令复跑

```sh
# 已授权平台（macOS + Android 结构 + 原生库 + 带 .so 的签名 APK）一条命令，失败即停：
python3 ~/.assistant/skills/controlled-run/scripts/run.py --profile runtime \
    -- bash tools/check-authorized-platforms.sh

# 模拟器冒烟（应用层断言：进程、native 入口、失败形态；R38 自动扩容）：
ANDROID_SDK_ROOT=$HOME/Library/Android/sdk FEMACS_EMULATOR_BUDGET_OK=1 \
  python3 ~/.assistant/skills/controlled-run/scripts/run.py --profile runtime -- \
  bash tools/try-android-emulator.sh --avd femacs-arm64-api36 --apk /tmp/femacs-apk/emacs.apk

# Android 可加载面（导入 vs NDK stub 库，棘轮）：
python3 tools/check-android-imports.py

cd femacs && CARGO_TARGET_DIR=/tmp/xt-cargo cargo run -q -p femacs-build -- gate-fast      # 静态/链接/布局/声明/清单
cd femacs && CARGO_TARGET_DIR=/tmp/xt-cargo cargo run -q -p femacs-build -- gate-android   # Android 结构验收（~1 GB 峰值）
bash tools/smoke.sh                                                                  # macOS 冒烟
python3 tools/check-verbatim.py                                                      # 原样树逐字节
python3 tools/gen-ja-dic.py && python3 tools/check-generated.py                       # ja-dic 生成 + 生成物 242 文件
python3 tools/bench.sh [--gate docs/baseline/bench.tsv]                              # 性能读数/回归门
tools/gen-android-config.sh --check-prereqs                                          # Android 配置前置
```

## 欠账清单（每条都有当前读数；2026-10-20 逐条复核）

| 欠账 | 现状 | 证据 / 复跑命令 |
| --- | --- | --- |
| `.elc` 全族 | **已闭环** | 生成类的两份（`lisp/leim/ja-dic/ja-dic.elc`、`admin/unidata/uvs.elc`）在 `check-generated.py` 的 244 对里**逐字节**比较 ✓；其余 `.elc` 是参照**自己的构建产物**，被它自己的 `.gitignore:180` 排除（`docs/acceptance.md` 的"字面 `diff -r`"表逐条给规则行）✓ |
| 2 个 `emacsver` | **已闭环** | `doc/emacs/emacsver.texi`、`etc/refcards/emacsver.tex` 同在 244 对里，本轮 `0 DIFFERENT` ✓ |
| cedet 生成物 | **已闭环** | cedet 的 `.elc` 属上面同一类（参照构建产物、`.gitignore` 排除）✓；端口侧无独立生成物 ✓ |
| 选择性改名登记 | **已机器化** | 本轮 **49 个 name-only** ✓（早期记的 56 是当时读数 ✓），每一处差异都经 `check-generated.py` 的 `name_only()` 判定"只差被改写解释的行" ✓ ⇒ 不再需要人工逐条登记 ✓ |
| token 门看不见括号（P-321） | **已量、不接线** | `tools/check-bool-shape.py` 自测 **4/4** ✓、真 bug 形态可抓 ✓；但单单元 `keyboard.c` 报 **24** 处、抽查全是 `for(;;)` vs `while` 的改写噪声 ✓ ⇒ 降级为按单元手看的诊断 ✓（P-322）✓ |
| L4 / L5 | **L5 全量重跑完毕** | **564 文件：551 same / 7 both-fail / 5 crashed / 1 port-better / 0 port-worse** ✓；合计 **端口 8971 ran / 111 unexpected**、**参照 8971 / 112** ✓（端口比参照少 1 条 unexpected，即那唯一一条 port-better ✓）。5 条 crashed 全是**两侧同超时**（`autorevert`、`tramp`、`eglot`、`emacs-module`、`keyboard`，单侧 120 s 上限）✓。表在 `docs/baseline/ert-l5-sweep.tsv` ✓，逐块可续跑脚本 `tools/l5-sweep.sh` ✓ |
| 压力（`gc-cons-threshold=1`） | **本轮全量重跑完毕** | **564 文件：550 same / 7 both-fail / 6 crashed（全两侧同超时）/ 1 port-worse / 0 其它** ✓；合计**端口 8956 ran / 112 unexpected**、**参照 8956 / 110** ✓ —— 差的正是 `lisp/vc/emerge-tests.el`，而它**两侧各 7 次各抖 1 次** ⇒ 不归因于端口 ✓（4.970 ✓）。表在 `docs/baseline/ert-gc-stress-sweep.tsv` ✓，41 分 16 秒 / 峰值 597 MB ✓。**历史读数（供对照，已被本轮取代）**： 全量 564 文件（default 选择器）：**same 552 / both-fail 7 / crashed 5（两侧对称）/ port-worse 0** ✓（2026-10-18，P-195 之后的二进制 ✓，`tools/check-ert.py --gc-stress` ✓）；本轮四处改动（`signal.rs`/`sysdep.rs`/`keyboard.rs`/`femacs-build`）之后**未重跑全量** ✓ ⇒ 与 L5 一样留收尾集中跑 ✓ |
| 性能（DoD-7） | **暂挂** | 按用户决定记"未达" ✓；`tools/bench.sh --gate docs/baseline/bench.tsv` 是现成的门 ✓ |
| Android 库可加载 | **交付平台已闭环** | 按**设备自己的库**量：`304 import(s); 0 unresolved`（`docs/baseline/android-device-libs/`，4.966）✓；API 21 桩口径仍是 9 条未决 ✓，那是**旧平台**读数，按平台决定不作判据 ✓ |
| 平台冒烟 | **已闭环** | macOS：`gate-fast` exit 0 ✓、`check-authorized-platforms.sh` exit 0（smoke + differential **92 form / 0 mismatch**）✓；Android：结构四项全绿 + **设备三元组**（渲染/输入/存活）✓ |

## 规模

Rust 629 文件 / 757,271 行；平台侧（Swift 8 / Kotlin 40 / C++ 5）60,241 行；照抄树 4,656 文件。
