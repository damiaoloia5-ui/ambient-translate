# Golden corpus — planning seed

52段原创标注文本、8组字幕状态序列；UTF-8字节offset、原文、保护类型、预期semantic和action可由规划校验器校验。尚未运行新产品classifier/translator，因此不是通过的产品测试。

动态页面category只提供文本样本，Phase3必须建立真实DOM生命周期fixture。Phase1扩至至少400独立标注段和冻结holdout；Phase6补齐合法音频，当前没有录音或影视素材。音频准入及11类内容见corpus-manifest.json。

保留UNKNOWN、敏感BLOCK与保护字面值；模型输出不作为标注真值。参考中文并非唯一允许译法。材料为本项目原创规划内容，发行权利随项目授权决定，不自称公共领域。
