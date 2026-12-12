const flow = (en) =>
  [
    'flowchart LR',
    ...(en
      ? [
          'A([Arrive]) --> B[Check in] --> C[Log title] --> D[Get ticket]',
          'D --> E[Write note] --> F[Tuck it in] --> G[Shelve it] --> H[Browse]',
          'H --> I[Read note] --> J[Trade in] --> K[Share] --> L([Go home])',
        ]
      : [
          'A([带书到场]) --> B[登记书名] --> C[检查书页] --> D[领取书票]',
          'D --> E[写张书签] --> F[夹进书里] --> G[分类上架] --> H[自由选书]',
          'H --> I[阅读书签] --> J[交还书票] --> K[分享故事] --> L([带书回家])',
        ]),
  ].join('\n');

function longRead(en) {
  const lines = en
    ? [
        'The light on the lake changes first. A narrow strip of silver appears underneath the reeds.',
        'The easiest way to notice reflection is to draw the horizon once, then turn the page upside down.',
        'When the wind picks up, every little wave catches a different part of the sky.',
        'At dusk, the lake holds the last blue of the afternoon. The trees turn almost black.',
      ]
    : [
        '湖面最先亮起来。芦苇丛下露出一线银白，等看清它的轮廓，远山才有了颜色。',
        '画倒影时，先在纸上轻轻标出岸线。将纸倒过来，观察树枝和水面交界的地方。',
        '风一起，每一小片波纹都接住了不同方向的天光，岸边的石头时隐时现。',
        '日落以后，湖水里还留着下午最后一点蓝。松树已经看不清枝叶，只剩深色的剪影。',
      ];
  let pieces = [],
    bytes = 0;
  const utf8 = new TextEncoder();
  for (let i = 0; bytes < 1048576; i++) {
    const block =
      '## ' +
      (en ? 'Light on the lake' : '湖光观察笔记') +
      ' · ' +
      (i + 1) +
      '\n\n' +
      lines
        .slice(i % 4)
        .concat(lines.slice(0, i % 4))
        .join('\n\n') +
      '\n\n';
    pieces.push(block);
    bytes += utf8.encode(block).length;
  }
  return pieces.join('');
}
export function samples(en) {
  return [
    [
      'file',
      en ? 'Welcome' : '欢迎使用',
      () =>
        en
          ? `# Hello, Jotiva 👋

Welcome to **Jotiva**, a free, open-source Markdown editor.

> Click any line and start typing. Move to another line to see it formatted.

## Today's plans

- [x] Find a Markdown editor
- [ ] Write a note for the next reader
- [ ] Pick a book for Saturday

## A little formatting

Select a word and make it **bold**. Try *italics*, ~~strikethrough~~ and \`inline code\`.

| Key | Action |
| --- | --- |
| Enter | Start a new line |
| Tab | Move to the next cell |
`
          : `# 你好，Jotiva 👋

欢迎使用 **Jotiva**，一款免费开源的 Markdown 编辑器。

> 点击任意一段，写下你的想法。光标移开，排版就会更新。

## 今天的计划

- [x] 找一款趁手的 Markdown 编辑器
- [ ] 写一张送给下一位读者的书签
- [ ] 挑一本书带去周六的换书会

## 常用语法

选中文字，试试**加粗**、*斜体*、~~删除线~~和 \`行内代码\`。

| 按键 | 操作 |
| --- | --- |
| Enter | 另起一行 |
| Tab | 在表格里跳到下一格 |
`,
    ],
    [
      'todo',
      en ? 'Book Swap' : '周末换书会',
      () =>
        en
          ? `# Saturday book swap

**2–4 pm** at Riverside Books. Meet by the long table.

> Bring a book you loved. Take home a new story.

## Before the doors open

- [x] Reserve two tables
- [ ] Print 30 bookmarks
- [ ] Set up a shelf for kids

| Time | Activity | Place |
| --- | --- | --- |
| 2:00 | Check in | Entrance |
| 2:15 | Pick a book | Main table |
| 3:00 | Share a story | Window seats |

## A note to the next reader

Pick a line you remember. Copy it onto a bookmark and tuck it into the page where you found it.`
          : `# 周末换书会

**周六下午两点到四点**，在河畔书店一楼长桌集合。

> 带一本读完的书，换一段没读过的故事。

## 提前准备

- [x] 借两张长桌
- [ ] 印好 30 张留言书签
- [ ] 留一排座位给小朋友

| 时间 | 活动 | 地点 |
| --- | --- | --- |
| 14:00 | 登记书名 | 门口 |
| 14:15 | 自由挑书 | 长桌 |
| 15:00 | 分享故事 | 窗边 |

## 写给下一位读者

挑一句反复读过的话，写在书签上，夹回它所在的那一页。`,
    ],
    [
      'flow',
      en ? 'Flowchart' : '流程图',
      () =>
        (en ? '# How the swap works' : '# 换书流程') +
        '\n\n```mermaid\n' +
        flow(en) +
        '\n```\n\n' +
        (en
          ? 'Change a step above and move the cursor out of the diagram.'
          : '改一个步骤，再把光标移出图表。'),
    ],
    [
      'source',
      en ? 'Code & math' : '代码与公式',
      () =>
        (en
          ? '# A circle on the lake\n\nA ripple spreads at speed $v$. After time $t$, the radius is $r=vt$.'
          : '# 湖面上的圆\n\n水波以速度 $v$ 扩散。经过时间 $t$，半径为 $r=vt$。') +
        '\n\n$$\nA = \\pi r^2 = \\pi v^2 t^2\n$$\n\n```js\nfunction area(speed, time) {\n  return Math.PI * (speed * time) ** 2;\n}\n```\n',
    ],
    ['book', en ? 'Long read' : '长文示例', () => longRead(en)],
    ['pen', en ? 'Untitled' : '空白文档', () => ''],
  ];
}
