# 设备速览

顶栏显示默认输出音量，面板可拖动主音量或将列出的其他输出设为默认。最多列出三个候选和十二个有独立音量的应用会话。同名会话按有效 ID 区分。网络、蓝牙和电量仅用于显示。只需要声音时可从清单删除其他三项读取权限。

运行 `lattide-ext render tools/extension/examples/device-panel --events`，发送下列两行模拟手势。预览不会操作系统，画面仍显示模拟值。

```jsonl
{"event":"slider","surface":"popup","slider":{"id":"master-1","value":30}}
{"event":"button","surface":"popup","buttonId":"output-2"}
```

真实设备的行 ID 每次从当前快照读取。不要把预览 ID 写进扩展，也不要持久化设备 ID。
