# Gate Runner — Ambient Translate

用法（PowerShell，项目根目录）：

```powershell
pwsh tools/gate/run.ps1 -Node planning        # P0 规划/环境检查
pwsh tools/gate/run.ps1 -Node core            # P1+ Rust fmt/clippy/test
pwsh tools/gate/run.ps1 -Node contracts       # schema/golden 校验
pwsh tools/gate/run.ps1 -Node web             # JS lint/typecheck/test/build
pwsh tools/gate/run.ps1 -Node all             # 顺序执行全部已实现节点
```

规则（见 docs/ZCODE_EXECUTION_PLAN.md）：
- 命令不存在或工具未安装 → 该节点 `NOT_RUN`，exitCode 如实记录，禁止 stub 返回成功。
- 每次运行把逐命令 `{command, exitCode, logPath}` 写入 `docs/evidence/gate-runs/`。
- 日志只包含合成/许可测试内容；真实用户文本不进入 repo。
