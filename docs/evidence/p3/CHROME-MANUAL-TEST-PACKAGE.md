# P3 Chrome Manual Test Package (Chrome-Automated = BLOCKED_EXTERNAL)

Google Chrome 153（本机安装版本）自 v136 起移除了 `--load-extension` 命令行加载能力，
自动化通道被浏览器厂商策略关闭。按计划记录：

```text
Chrome-Automated = BLOCKED_EXTERNAL
Chrome-Manual    = 按真实结果（本文件为人工测试准备包）
```

## 人工验证步骤（约 3 分钟）

1. **安装扩展（开发者模式）**
   - 打开 `chrome://extensions`
   - 右上角开启「开发者模式」
   - 点击「加载已解压的扩展程序」，选择目录：
     `D:\AIProjects\ambient-translate\extensions\browser-extension\dist`
   - 确认出现 "Ambient Translate 0.1.0"

2. **注册 native host（自动）**
   - 运行 `python tools/e2e/register_chrome_host.py`
   - 脚本写入 HKCU 注册表并在退出时提示；测试完成后运行
     `python tools/e2e/register_chrome_host.py --cleanup` 移除

3. **验证用页面**（fixture 服务器，启动 `python -m http.server 8124 --bind 127.0.0.1 --directory tests/fixtures/web/pages`）
   - 打开 `http://127.0.0.1:8124/02_code_protection.html`
   - 点击扩展图标 → 点 "Translate" 按钮三次中的第一个（翻译页面）
   - **预期**：正文变中文；`npm install --save-dev typescript` 与
     `docker compose up -d` 保持英文原文（字节级保护）

4. **模式切换**
   - 点 "Original" → 页面恢复英文
   - 点 "Bilingual" → 中英对照
   - 重新点 "Translated" → 中文

5. **动态页面**
   - 打开 `http://127.0.0.1:8124/10_dynamic_mutation.html` → 翻译
   - 等 5 秒（页面自动注入两段新英文）
   - **预期**：新段落也被翻译；已翻译段落不变

6. **公网站点**
   - 打开 `https://example.com/` → 翻译 → **预期**：出现中文（示例域名等）

## 记录方式

任一步骤完成后，把结果（成功/失败 + 截图可选）记入
`docs/evidence/p3/chrome-manual-<date>.md`，gate-status.json 的
`P3-CHROME-MANUAL` 按真实结果更新。自动化证据不可用不代表人工
证据不可用；两者在本 gate 中分开记录。
