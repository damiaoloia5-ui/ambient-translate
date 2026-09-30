import { hilog } from '@kit.PerformanceAnalysisKit';

enum SubtitleState {
  Ready,
  Preparing,
  Listening
}

function stateText(s: SubtitleState): string {
  switch (s) {
    case SubtitleState.Ready:
      return '准备就绪';
    case SubtitleState.Preparing:
      return '正在初始化…';
    case SubtitleState.Listening:
      return '正在监听声音';
    default:
      return '';
  }
}

@Entry
@Component
struct Index {
  @State state: SubtitleState = SubtitleState.Ready;
  @State statusLine: string = '播放英文内容后，点击“开始字幕”';

  toggle(): void {
    if (this.state === SubtitleState.Listening) {
      this.state = SubtitleState.Ready;
      this.statusLine = '已停止。再次点击“开始字幕”重新开始';
      return;
    }
    this.state = SubtitleState.Preparing;
    // The engine wiring lands with the subtitle pipeline stages; the
    // button/state surface is the product contract from day one.
    setTimeout(() => {
      this.state = SubtitleState.Listening;
      this.statusLine = '正在监听声音，字幕将显示在这里';
    }, 400);
  }

  build() {
    Column({ space: 16 }) {
      Text('Ambient Translate')
        .fontSize(26)
        .fontWeight(FontWeight.Bold)
        .margin({ top: 64 })
      Text(this.statusLine)
        .fontSize(14)
        .fontColor('#666666')
      Button(this.state === SubtitleState.Listening ? '停止字幕' : '开始字幕')
        .fontSize(18)
        .width('70%')
        .height(48)
        .margin({ top: 24 })
        .onClick(() => this.toggle())
      Row({ space: 8 }) {
        Circle({ width: 10, height: 10 })
          .fill(this.state === SubtitleState.Listening ? '#2e7d32' : '#9e9e9e')
        Text(stateText(this.state))
          .fontSize(14)
      }
      .margin({ top: 8 })
    }
    .width('100%')
    .height('100%')
    .alignItems(HorizontalAlign.Center)
  }
}
