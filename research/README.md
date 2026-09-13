# Research evidence

NOT PRODUCTION CODE。此目录包含规划输入、审计证据和可丢弃隔离测试副本。

- `evidence/user-request.md`：用户完整任务副本，供需求追踪。
- `evidence/legacy-source-before.json`：旧Git被跟踪文件的修改前SHA-256。
- `evidence/legacy-tests.trx`、`legacy-test-output.txt`：首次失败，.NET runtime路径指向错误；保留失败证据。
- `evidence/legacy-tests-verified.trx`、`legacy-test-verified.txt`：临时修正测试子进程DOTNET_ROOT后3/3通过；仍有NU1900漏洞数据查询TLS警告。
- `legacy-validation/source`：由旧repo HEAD git archive得到的隔离副本及其build/obj，不进入新产品或Git。

没有启动旧托盘、未运行会联网的旧selftest、未安装OCR语言包、没有读取真实用户屏幕/音频或AppData秘密。旧源码位置不变。验证命令和最终一致性证据由规划校验器生成。

## Planning 1.1：可移植校验

只需 Python 3.10+ 标准库；workspace-full 另需 Git。将根目录 README/LICENSE_MATRIX、docs、tools、tests/golden、research/README 与 research/evidence 一起复制到任意目录即可校验。无需复制 research/legacy-validation、research/work 或旧 DeskTranslate；不要求当前工作目录就是规划包，校验器根据自身位置定位包。

```powershell
python tools/validate_planning.py --mode artifact-only
python tools/validate_planning.py --mode workspace-full --legacy-root '<旧DeskTranslate仓库实际根目录>'
$env:AMBIENT_TRANSLATE_LEGACY_ROOT = '<旧DeskTranslate仓库实际根目录>'
python tools/validate_planning.py --mode workspace-full
python tools/validate_planning.py --mode artifact-only --output '<新的证据输出文件.json>'
python tools/test_validate_planning.py --legacy-root '<旧DeskTranslate仓库实际根目录>'
```

上面尖括号内容替换为实际路径。显式 --legacy-root 优先于环境变量。默认模式 artifact-only 不访问旧库，即使环境变量指向不存在的位置也不影响规划包检查。--output 相对路径以命令工作目录为基准；默认输出在包内 research/evidence。

| 模式 / 情况 | 检查或结果 | exit code |
|---|---|---|
| artifact-only | 文档/本地Markdown目标/fence、ADR、14 Phase、70原需求+A–I、golden UTF8 spans、字幕防过期断言、来源/许可元数据、历史证据SHA256、DAG | PASS=0；损坏=1 |
| workspace-full + 正确旧库 | 以上全部，另核根目录身份、31源码hash、HEAD/branch/status、历史3/3 TRX及检查前后快照一致 | PASS=0；变化/错误=1 |
| workspace-full 无路径 | BLOCKED_EXTERNAL_LEGACY_ROOT，规划错误仍单独报告 | 2（仅缺路径时） |
| workspace-full 错误根目录 | FAIL + LEGACY_ROOT_INVALID，一次明确身份失败，不批量报Missing source | 1 |
| 输出文件已存在 | FAIL + EVIDENCE_OUTPUT_EXISTS；原文件字节不变 | 1 |

workspace-full 是只读复核，Git命令关闭可选锁写入；检查跟踪源码和Git可见状态，不声称扫描全部被忽略文件或重新运行.NET测试。TRX来源明确为Planning 1.0隔离测试，3/3通过；旧NU1900/TLS漏洞数据查询仍未验证。规划校验不运行产品算法、采集API、模型benchmark或签名/商店审批。

## Immutable evidence

[Planning 1.0 evidence catalog](evidence/evidence-catalog-planning-1.0.json)固定8份历史输入的大小/SHA256，原 planning-validation.json PASS 与 delivery-manifest.json 保持原字节。旧delivery-manifest记录1.0时的文档hash，不用于校验已修订的1.1文档。catalog提供完整性比对，不能替代来源签名或防止catalog与证据被共同篡改。

每次校验独占创建 `planning-validation-artifact-<UTC timestamp>-<unique suffix>.json` 或 `planning-validation-workspace-<UTC timestamp>-<unique suffix>.json`，支持 --output 指向新的文件；绝不覆盖同名文件。包含mode、workingDirectory、legacyRoot是否提供/参数来源/路径SHA256摘要、timestamp、validatorVersion、validatorSha256、gitRevision（不可用为null），不在legacyRoot字段或错误文本泄露原始旧库路径。

回归报告 `planning-validator-regression-<timestamp>.json` 记录每次子进程结果、报告hash、测试脚本hash；故意损坏fixture得到FAIL才算该回归通过。临时副本保留在忽略的research/work，可独立查看；不写旧库。最终1.1另生成版本化delivery manifest，包含当前规划及选定验证证据的hash，排除临时副本/构建产物；该manifest不自哈希、不包含后续运行输出，也不覆盖1.0清单。
