async function sendToActiveTab(message: unknown): Promise<Record<string, unknown> | undefined> {
  const [tab] = await chrome.tabs.query({ active: true, currentWindow: true });
  if (!tab?.id) return undefined;
  return chrome.tabs.sendMessage(tab.id, message);
}

document.getElementById("translate")!.addEventListener("click", async () => {
  const r = await sendToActiveTab({ type: "translate-page", mode: "TRANSLATED" });
  setStatus(r);
});

document.getElementById("bilingual")!.addEventListener("click", async () => {
  const r = await sendToActiveTab({ type: "set-mode", mode: "BILINGUAL" });
  setStatus(r);
});

document.getElementById("original")!.addEventListener("click", async () => {
  const r = await sendToActiveTab({ type: "set-mode", mode: "ORIGINAL" });
  setStatus(r);
});

function setStatus(r: Record<string, unknown> | undefined): void {
  const el = document.getElementById("status")!;
  el.textContent = r ? "完成" : "无法连接页面（请刷新后重试）";
}
