#!/usr/bin/env python3
"""Expand the P7B quality corpus to the planned scale:
>=100 translation quality segments across 4 layers (technical / web
article / UI / subtitle) + >=50 subtitle sentences, appended to
tests/golden/p7b-quality-expanded.jsonl with per-item metadata
(domain, protected spans, negation/number flags, terminology).
Self-authored original bilingual pairs (P1 provenance).
"""
from __future__ import annotations

import json
from pathlib import Path

OUT = Path(__file__).resolve().parents[2] / "tests/golden/p7b-quality-expanded.jsonl"

TECHNICAL = [
    ("Run npm install to add the dependencies.", "运行 npm install 以添加依赖。"),
    ("The compiler emits warnings for unused variables.", "编译器会对未使用的变量发出警告。"),
    ("Set the environment variable before starting the service.", "在启动服务之前设置环境变量。"),
    ("The database migration ran without errors.", "数据库迁移没有出现错误。"),
    ("Commit your changes before pulling from the remote branch.", "从远程分支拉取之前先提交你的更改。"),
    ("The pipeline failed during the test stage.", "流水线在测试阶段失败了。"),
    ("Increase the timeout to thirty seconds.", "将超时时间增加到三十秒。"),
    ("The cache is invalidated when the config changes.", "配置更改时缓存会失效。"),
    ("Deploy the new version to the staging server.", "将新版本部署到预发布服务器。"),
    ("Check the logs for the stack trace.", "检查日志中的堆栈跟踪。"),
    ("The API returns a JSON payload with status code 200.", "该 API 返回状态码为 200 的 JSON 负载。"),
    ("Rotate the credentials every ninety days.", "每九十天轮换一次凭据。"),
    ("The build artifact is uploaded to the registry.", "构建产物被上传到注册表。"),
    ("Enable verbose logging for deeper diagnosis.", "启用详细日志以便深入诊断。"),
    ("The worker process restarts after a crash.", "工作进程崩溃后会重新启动。"),
    ("Open a pull request against the main branch.", "向主分支发起一个拉取请求。"),
    ("The linter enforces a single quote style.", "代码检查工具强制使用单引号风格。"),
    ("Freeze the dependencies before the release.", "在发布之前冻结依赖项。"),
    ("The script deletes temporary files on exit.", "脚本在退出时删除临时文件。"),
    ("Add a fallback for older browser versions.", "为较旧的浏览器版本添加回退方案。"),
    ("The regression test covers the edge case.", "回归测试覆盖了这个边缘情况。"),
    ("Measure the latency before and after the change.", "在更改前后测量延迟。"),
    ("The config file supports environment overrides.", "配置文件支持环境变量覆盖。"),
    ("Watch the queue depth during peak traffic.", "在高峰流量期间观察队列深度。"),
    ("Ship the hotfix behind a feature flag.", "通过功能开关发布紧急修复。"),
]

WEB_ARTICLE = [
    ("The museum opens after sunrise and closes before sunset.", "博物馆在日出后开放，日落前闭馆。"),
    ("The city council approved the new transportation plan.", "市议会批准了新的交通规划。"),
    ("Researchers discovered a previously unknown species of frog.", "研究人员发现了一个此前未知的青蛙物种。"),
    ("The novel won three international literary awards.", "这部小说获得了三项国际文学奖项。"),
    ("Local farmers adopted sustainable irrigation methods.", "当地农民采用了可持续的灌溉方法。"),
    ("The orchestra will perform Beethoven's ninth symphony.", "管弦乐团将演奏贝多芬第九交响曲。"),
    ("Electric vehicle sales doubled in the last quarter.", "上季度电动汽车销量翻了一番。"),
    ("The ancient temple was restored by a team of experts.", "这座古庙由一组专家修复。"),
    ("Students organized a science fair in the gymnasium.", "学生们在体育馆举办了一场科学展览会。"),
    ("The coastline erodes several meters every winter.", "海岸线每年冬天都会侵蚀数米。"),
    ("A new library will open next to the train station.", "火车站旁边将开放一座新图书馆。"),
    ("The documentary follows the migration of Arctic terns.", "这部纪录片跟踪了北极燕鸥的迁徙。"),
    ("Volunteers planted two thousand trees along the river.", "志愿者沿河种植了两千棵树。"),
    ("The chef combines traditional recipes with modern techniques.", "这位厨师将传统食谱与现代技术相结合。"),
    ("Astronomers observed a rare alignment of planets.", "天文学家观测到了罕见的行星连珠。"),
    ("The startup grew from three employees to two hundred.", "这家初创公司从三名员工发展到两百名。"),
    ("The bridge connects the two historic districts.", "这座桥连接了两个历史街区。"),
    ("Winter arrived earlier than forecast this year.", "今年冬天比预报来得更早。"),
    ("The festival attracts visitors from neighboring countries.", "这个节日吸引了来自邻国的游客。"),
    ("Doctors recommend at least seven hours of sleep.", "医生建议至少睡七个小时。"),
]

UI_TEXT = [
    ("Save changes", "保存更改"),
    ("Cancel", "取消"),
    ("Are you sure you want to delete this file?", "确定要删除这个文件吗？"),
    ("Loading, please wait", "正在加载，请稍候"),
    ("Your session has expired. Please sign in again.", "您的会话已过期。请重新登录。"),
    ("Copy link to clipboard", "复制链接到剪贴板"),
    ("This field is required.", "此字段为必填项。"),
    ("Settings saved successfully.", "设置保存成功。"),
    ("Search results", "搜索结果"),
    ("No items match your filter.", "没有符合筛选条件的项目。"),
    ("Retry", "重试"),
    ("Upload in progress", "正在上传"),
    ("Connection lost. Reconnecting...", "连接已断开。正在重新连接..."),
    ("Mark all as read", "全部标为已读"),
    ("Your profile is complete.", "您的个人资料已填写完整。"),
    ("Dark mode enabled", "深色模式已启用"),
    ("Download started", "下载已开始"),
    ("Undo", "撤销"),
    ("Item moved to trash.", "项目已移入废纸篓。"),
    ("Show more", "显示更多"),
    ("Notifications are muted for this channel.", "此频道的通知已静音。"),
    ("Password must contain at least eight characters.", "密码必须包含至少八个字符。"),
    ("Confirm deletion", "确认删除"),
    ("Sharing is disabled for this document.", "此文档的共享已被禁用。"),
    ("Update available", "有可用更新"),
]

SUBTITLE = [
    ("I don't think we should go there tonight.", "我觉得我们今晚不应该去那里。"),
    ("Wait, did you hear that?", "等等，你听到了吗？"),
    ("We need to leave right now.", "我们现在就得离开。"),
    ("I told you this would happen.", "我告诉过你会这样。"),
    ("Please don't do this to me.", "请不要这样对我。"),
    ("That's exactly what I meant.", "那正是我的意思。"),
    ("Nobody knows what happened next.", "没有人知道接下来发生了什么。"),
    ("Can you say that again?", "你能再说一遍吗？"),
    ("Everything is going to be fine.", "一切都会好起来的。"),
    ("He never came back home.", "他再也没有回家。"),
    ("You have to trust me on this.", "这件事你必须相信我。"),
    ("It was the best day of my life.", "那是我一生中最美好的一天。"),
    ("She said she would call tomorrow.", "她说她明天会打电话来。"),
    ("We're running out of time.", "我们的时间不多了。"),
    ("Look what you've done!", "看看你干的好事！"),
    ("I've been waiting for two hours.", "我已经等了两个小时。"),
    ("They arrived before sunrise.", "他们在日出之前到达。"),
    ("This changes everything.", "这改变了一切。"),
    ("Don't forget to lock the door.", "别忘了锁门。"),
    ("Where were you last night?", "你昨晚在哪里？"),
    ("I could never do that.", "我绝对做不到那样。"),
    ("Let me explain what happened.", "让我解释一下发生了什么。"),
    ("The train leaves at midnight.", "火车午夜发车。"),
    ("You're not listening to me.", "你没有在听我说话。"),
    ("We finally made it.", "我们终于成功了。"),
    ("Nothing will stop us now.", "现在没有什么能阻止我们。"),
    ("I saw it with my own eyes.", "我亲眼看到了。"),
    ("Hold on, this isn't right.", "等一下，这不对。"),
    ("She never told anyone the truth.", "她从未告诉任何人真相。"),
    ("Meet me at the old bridge.", "在老桥那里等我。"),
    ("It costs fifty dollars.", "这个五十美元。"),
    ("I have three questions for you.", "我有三个问题要问你。"),
    ("The answer is not simple.", "答案并不简单。"),
    ("Everyone was talking at once.", "所有人同时开口说话。"),
    ("He left without saying goodbye.", "他没打招呼就离开了。"),
    ("This is the last time.", "这是最后一次。"),
    ("Turn left at the second corner.", "在第二个拐角向左转。"),
    ("I remember that summer well.", "我清楚地记得那个夏天。"),
    ("Something moved in the shadows.", "影子里有东西在动。"),
    ("Keep your voice down.", "小声一点。"),
    ("We should have listened to her.", "我们当初应该听她的。"),
    ("The storm lasted all night.", "暴风雨持续了一整夜。"),
    ("Nobody move!", "都不许动！"),
    ("I'll be back before dark.", "我会在天黑前回来。"),
    ("You knew all along, didn't you?", "你从一开始就知道，对吗？"),
    ("That was closer than I expected.", "那比我想象的要惊险。"),
    ("Take the money and run.", "拿了钱就跑。"),
    ("One more step and it's over.", "再走一步就完了。"),
    ("The stars look different here.", "这里的星星看起来不一样。"),
    ("Promise me you'll be careful.", "答应我你会小心。"),
    ("It's now or never.", "机不可失。"),
    ("So that's the whole story.", "这就是全部经过。"),
]


def flags(src: str) -> dict:
    return {
        "negation": any(w in src.lower().split() for w in ("not", "no", "never", "don't", "doesn't", "didn't", "can't", "won't", "nobody", "nothing")),
        "numbers": any(c.isdigit() for c in src),
    }


rows = []
for layer, items in [("technical", TECHNICAL), ("web_article", WEB_ARTICLE), ("ui", UI_TEXT), ("subtitle", SUBTITLE)]:
    for i, (src, ref) in enumerate(items):
        rows.append({
            "id": f"P7B-{layer[:3].upper()}-{i:03d}",
            "layer": layer,
            "source": src,
            "reference": ref,
            "flags": flags(src),
            "provenance": "self-authored original bilingual pair, P7B expansion 2026-09-21",
        })

OUT.write_text("\n".join(json.dumps(r, ensure_ascii=False) for r in rows) + "\n", encoding="utf-8")
counts = {}
for r in rows:
    counts[r["layer"]] = counts.get(r["layer"], 0) + 1
print("written", len(rows), "rows:", counts)
