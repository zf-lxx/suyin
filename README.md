# 溯因

溯因是一个并发、插件式的市场异动采集器。你给它一句想核对的事，例如「油价暴涨、科技与黄金下跌，发生了什么」。它同时去拉行情和多路新闻，先用价格判断这句话里的涨跌是否成立，再用标题寻找可能的驱动，最后写成一份 JSON 报告。

价格和标题各干各的。行情只回答「方向和幅度是不是这样」；标题只回答「人们正在讨论什么」。两边对不上，报告会明说，而不是把同时发生写成因果关系。颜色在台面上也只表示数字涨跌，不表示利好或利空。

这不是交易信号，也不是研报。它不预测下一根 K 线，不给仓位建议。

## 仓库里有什么

| 路径 | 作用 |
| --- | --- |
| `suyin/` | Rust 采集引擎，可以单独编译、单独跑 |
| `suyin/sources.toml` | 源清单。加一节 `[[source]]` 就多一路并发，不必改调度 |
| `suyin/src/` | 引擎、插件、归因、去重、沉淀 |
| `src/components/desk.tsx` | 台面：问句、前提核对、驱动、标题筛选 |
| `src/lib/suyin-api.ts` | 台面怎么调用二进制，并把最近一次报告写成 `suyin/data/latest.json` |
| `src/lib/suyin-types.ts` | 报告的 TypeScript 形状，字段与引擎 JSON 对齐 |
| `src/routes/index.tsx` | 台面入口：先读快照，再交给 `Desk` |
| `src/styles.css` | 台面的颜色和字体 |

`src/` 这几份是产品界面，不是一个能独立 `npm install` 的网站。它们依赖宿主应用里的路由、按钮和路径别名（`@/`）。克隆本仓库之后，命令行引擎是完整的；网页台面需要套回那个宿主才能编译。

构建产物、账本和最新快照不进仓库。`suyin/target/`、`suyin/data/*.json`、`suyin/data/*.jsonl` 都在 `.gitignore` 里。快照是一次采集的结果，账本会随运行变长，放进 git 只会制造噪音。

## 环境

- Rust stable，`edition = "2021"`。本仓库在 Rust 1.99 上编过。
- 需要出网。行情来自 Yahoo Finance 的 chart 接口，新闻来自 RSS、Google News RSS 和 Hacker News Algolia。这些都是公开页面，没有 API key，也没有登录。
- 不需要数据库。沉淀是本地一个 JSON Lines 文件。

## 快速开始

在仓库根目录：

```bash
cargo build --release --manifest-path suyin/Cargo.toml

# 看看有哪些插件类型
./suyin/target/release/suyin plugins

# 拉全部源，问句留空时用默认句
./suyin/target/release/suyin collect \
  --config suyin/sources.toml \
  --ledger suyin/data/ledger.jsonl \
  --out suyin/data/latest.json
```

开发时也可以不先装 release：

```bash
cargo run --manifest-path suyin/Cargo.toml -- collect \
  --config suyin/sources.toml \
  --query "美联储 加息 美债收益率 通胀" \
  --ledger suyin/data/ledger.jsonl \
  --out -
```

`--out -` 把整份 JSON 打到标准输出。进度写在标准错误，不会污染 JSON：

```text
suyin: 24 个插件，60 条标题，9 个报价，沉淀 +18 / 120，8420 ms
```

默认路径是按「在仓库根目录运行」写的：配置 `suyin/sources.toml`，账本 `suyin/data/ledger.jsonl`，输出标准输出。如果人已经 `cd suyin`，要把这些路径改成相对 crate 目录的写法，例如 `--config sources.toml`。

## 命令行

```text
suyin plugins
suyin collect [--config PATH] [--query TEXT] [--ledger PATH] [--out PATH|-]
```

| 参数 | 默认 | 说明 |
| --- | --- | --- |
| `--config` | `suyin/sources.toml` | 源清单 |
| `--query` | 空，引擎会换成默认问句 | 这次要核对的话，最长会先被清洗 |
| `--ledger` | `suyin/data/ledger.jsonl` | 只追加的标题账本 |
| `--out` | `-` | 报告写到文件，或 `-` 表示标准输出 |

问句为空，或清洗后什么都不剩时，使用：

```text
油价 黄金 科技股 美债 发生了什么
```

`plugins` 只打印当前能接的类型，不访问网络。

## 一次采集里发生什么

1. 读 `sources.toml`，校验插件 `id` 非空且不重复。`enabled = false` 的节直接跳过。
2. 并发上限、单主机上限、超时按配置取值，再夹紧：并行 1–32，单主机 1–8，超时 8–60 秒。缺省是并行 12、单主机 4、超时 30 秒。
3. 为清单里每一个启用的源构造一个插件。另外临时挂两路 Google News：`q-en`（英文）和 `q-zh`（中文），查询是「问句 + `when:2d`」，权重 1.35。这两路不写进配置，每次提问都有。
4. 所有插件放进同一个 `JoinSet`。每个插件自己的超时一到就记为失败，不拖垮整次采集。
5. 成功的批次合并标题和报价。单个插件失败只变成一条 `sources[]` 记录，`ok: false`，错误截到 180 字。
6. 给标题打主题、打分、折叠近似重复，选出驱动，再根据价格组合选一个行情形态。
7. 问句按标点拆成短句。能认出「什么东西、涨还是跌」的短句，会和盘面比较，得到前提成立、不符，或幅度不明显。
8. 新标题按内容 id 追加进账本。已经见过的不重写。
9. 对外只保留得分最高的 60 条标题。驱动最多 4 组，每组最多 3 条代表标题。

有插件失败时，简报的注意事项里会补一句「这次有 N 个插件没有返回」。只要还有别的源成功，整次命令仍然成功退出。全部行情都失败时，行情插件自己返回错误，其他新闻源照常。

## 源清单

文件开头三个数作用于整次运行，不作用于单个插件：

```toml
parallel = 12      # 全局同时在飞的请求上限
per_host = 4       # 同一个网站的上限
timeout_secs = 30  # 单个插件的墙钟超时
```

每一节 `[[source]]` 的公共字段：

| 字段 | 必填 | 默认 | 说明 |
| --- | --- | --- | --- |
| `kind` | 是 | — | `rss`、`google_news`、`yahoo_quotes`、`hn`、`exec` |
| `id` | 是 | — | 稳定标识，报告和日志里用它 |
| `title` | 是 | — | 给人看的名字 |
| `limit` | 否 | 15 | 这一路最多收多少条。Google News 再夹到 1–30，HN 夹到 1–20 |
| `weight` | 否 | 1.0 | 乘进标题分数。权威源可以高于 1，论坛可以低于 1 |
| `lanes` | 否 | 空 | 这条源预先提示的主题。标题自己认不出主题时才用它 |
| `enabled` | 否 | `true` | `false` 时引擎当这节不存在 |

未知的 `kind` 会让整次采集直接失败，并列出已有类型。这是配置错误，不是单源失败。

### `rss`

拉一个 RSS 或 Atom 地址，自己解析，不依赖外部 XML 库做业务判断。条目、摘要、发布时间、发布者都从 feed 里取。发布者经常写在标题末尾的 ` - 媒体名` 里，解析时会拆开。

```toml
[[source]]
kind = "rss"
id = "fed"
title = "美联储新闻稿"
url = "https://www.federalreserve.gov/feeds/press_all.xml"
lanes = ["rates"]
limit = 8
weight = 1.35
```

`url` 必填。

### `google_news`

请求 `https://news.google.com/rss/search`。`q` 原样编码，所以可以写 Google 的时间限定，例如 `when:2d`。

```toml
[[source]]
kind = "google_news"
id = "gn-zh"
title = "Google 新闻 · 中文市场"
query = "(油价 OR 原油 OR 黄金 OR 美联储) when:2d"
hl = "zh-CN"
gl = "CN"
ceid = "CN:zh-Hans"
limit = 16
weight = 1.2
```

`query` 必填。`hl` / `gl` / `ceid` 缺省是 `en-US` / `US` / `US:en`。

### `yahoo_quotes`

每个代码单独请求：

```text
https://query1.finance.yahoo.com/v8/finance/chart/{symbol}?interval=1d&range=10d
```

`symbols` 的每一项是用 `|` 分开的四段，至少要有前三段：

```text
代码|显示名|分组|单位
```

单位省略时当成 `price`。`yield` 表示这是收益率：变动用基点（bp）而不是百分比，台面和简报都会按这个单位说话。

```toml
[[source]]
kind = "yahoo_quotes"
id = "tape"
title = "行情"
weight = 1.0
symbols = [
  "CL=F|WTI 原油|oil|price",
  "BZ=F|布伦特|oil|price",
  "GC=F|黄金|gold|price",
  "SI=F|白银|metal|price",
  "^IXIC|纳斯达克|tech|price",
  "^GSPC|标普 500|equity|price",
  "^TNX|美债10Y|rates|yield",
  "DX-Y.NYB|美元指数|fx|price",
  "BTC-USD|比特币|crypto|price",
]
```

分组名会进前提核对和台面筛选。和主题通道同名的分组（`oil`、`tech`、`rates`、`fx`、`crypto`、`equity`）点一下报价条就能筛标题。`metal` 在台面上归到黄金通道。

单个代码失败不会丢掉整路行情，失败名单写进这条源的 `warning`。一个报价都没有时，这条源记为失败。

价格取最近一根日线的收盘，前一根收盘用来算涨跌。`range=10d` 是为了跨过周末还能看到前一交易日。

### `hn`

Hacker News 的 Algolia `search_by_date`，`tags=story`。没有外链时，用 `https://news.ycombinator.com/item?id=...`。

```toml
[[source]]
kind = "hn"
id = "hn-tech"
title = "HN · 芯片"
query = "nvidia"
lanes = ["tech"]
limit = 6
weight = 0.45
```

`query` 必填。权重默认就该低：讨论区标题比通讯社更吵，只用来补充，不该盖过主源。

### `exec`

外挂一个命令。引擎不解析你的脚本，只认标准输出。

- 环境变量 `SUYIN_QUERY` 是这次问句。
- 进程必须成功退出。
- 标准输出是一个 JSON 数组，最多取 30 条。
- 每条至少要有非空 `title`，以及 `http` 或 `https` 开头的 `url`。
- 可选：`summary`（截到 240 字）、`published`（Unix 秒）、`publisher`。
- 墙钟 12 秒。超时或非零退出记为这个插件失败。
- 命令字符串不能含换行，参数不能含 NUL。

```toml
[[source]]
kind = "exec"
id = "example-exec"
title = "外部脚本"
command = "python3"
args = ["suyin/plugins/example.py"]
enabled = false
```

脚本只要打印这样的数组：

```python
import json, os
print(json.dumps([
    {
        "title": "示例标题",
        "url": "https://example.com/story",
        "summary": os.environ.get("SUYIN_QUERY", ""),
        "published": 1760000000,
        "publisher": "example",
    }
]))
```

`enabled = false` 时这节不参加调度。接上自己的源之前保持这样。

## 主题通道

标题和摘要拼在一起，用一组中英关键词归到通道。一条标题可以同时落在多个通道。什么都匹配不上时：源上如果写了 `lanes`，就用那些提示；否则记为 `other`。

| id | 台面名称 | 简报名称 | 在认什么 |
| --- | --- | --- | --- |
| `oil` | 原油 | 原油与供给 | 原油、布伦特、WTI、OPEC、油价 |
| `geo` | 地缘 | 地缘与航运 | 霍尔木兹、油轮、红海、中东、俄乌 |
| `rates` | 利率 | 利率与美联储 | 美联储、加息降息、美债、CPI、非农 |
| `tech` | 科技 | 科技与芯片 | 纳斯达克、英伟达、半导体、人工智能 |
| `gold` | 黄金 | 黄金 | 金价、现货金、XAU。单独出现「黄金」还要像在说价格，避免把黄金股财报算进来 |
| `fx` | 美元 | 美元 | 美元指数、DXY |
| `crypto` | 加密 | 加密资产 | 比特币 |
| `equity` | 股市 | 股市 | 标普、美股、华尔街 |

英文关键词按词边界匹配，避免 `oil` 命中 `foil` 这类情况。中文按子串匹配。

## 标题怎么打分、怎么折叠

分数先看源的权重和新鲜度：

```text
age_h  = 距发布时间的小时数；没有时间就按 36 小时
score  = weight × exp(-age_h / 30)
```

问句里能认出的主题如果也出现在这条标题的通道上，分数再乘 1.75。超过 120 小时的标题再乘 0.25，旧闻留在列表里，但很难排到前面。

折叠用标题 token 的 Jaccard 相似度。相似度 ≥ 0.72 视为同一件事，留下分数更高的那条，其余来源名放进 `also`（最多三个）。所以同一则通稿被五家转载时，台面只出现一次，下面写「另见」。

对外的 `items` 已按分数从高到低截到 60 条。台面默认先显示 8 条，其余需要展开。

驱动按通道聚合这些标题：通道总分、条数，以及该通道里分数最高的三条。只保留前 4 个通道。驱动是「这个主题上有哪些标题被排到前面」，不是「这个主题导致了价格变化」。

## 前提：问句里的涨跌是否成立

问句按 `，。,.、;；` 和换行切开。每一小句必须同时满足两件事才会变成一条前提：

1. 能认出方向。上涨词包括「涨、上涨、暴涨、走高、surge、rally」等；下跌词包括「跌、下跌、下挫、slump、drop」等。两个方向都有，或都没有，这一小句就放弃。
2. 能认出对象：油价、黄金、科技股、美债收益率、美元。中英关键词都认。同一对象只保留第一次。

然后拿盘面比：

| 对象 | 用哪条腿 | 单位 | 不明显的阈值 |
| --- | --- | --- | --- |
| 油价 | 优先 `CL=F`，否则 `BZ=F`，再否则 `oil` 分组的平均涨跌 | % | 绝对值 < 0.45 |
| 黄金 | `GC=F`，否则 `gold` 分组 | % | < 0.35 |
| 科技股 | `^IXIC`，否则 `NQ=F`，再否则 `tech` 分组 | % | < 0.35 |
| 美元 | `DX-Y.NYB`，否则 `fx` 分组 | % | < 0.25 |
| 美债收益率 | `^TNX` 的基点变动，否则 `rates` 分组 | bp | 绝对值 < 2 |

比较结果：

- 方向一致，且幅度过了阈值：`holds: true`，台面写「方向成立」。
- 方向相反，且幅度过了阈值：`holds: false`，台面写「与盘面不符」。
- 有报价但幅度不够：`holds: null`，台面写「幅度不明显」。
- 没有这条腿的报价：`holds: null`，`observed` 为空。

默认问句里没有涨跌动词，所以不会产生前提。想看核对，问句里要写出方向，例如「油价暴涨、科技与黄金下跌」。

## 行情形态

形态只看四条腿：原油、黄金、科技、美债 10Y 的基点。美元会写进盘面那句话，也参与「波动很轻」的判断，但不单独构成一个形态。

按顺序匹配，先命中先用：

| id | 名称 | 条件（都要有对应报价） |
| --- | --- | --- |
| `no_tape` | 没有行情对照 | 四条腿全空。此时标题只能说明人们在讨论什么 |
| `supply_and_duration` | 供给冲击叠久期压缩 | 油 > +0.8%，科技 < −0.4%，黄金 < −0.15%，美债 > +1.5bp |
| `geopolitical_risk_off` | 地缘风险溢价 | 油 > +0.8%，科技 < −0.4%，黄金 > +0.4% |
| `inflation_with_bid` | 再通胀，风险资产还没塌 | 油 > +0.8%，美债 > +2bp，科技没有同步大跌（> −0.3% 或没有科技报价时按 0） |
| `rates_shock` | 利率冲击 | 美债 > +4bp，科技 < −0.5%，黄金不强（< +0.2% 或没有报价） |
| `growth_scare` | 成长股风险偏好退潮 | 科技 < −1%，原油安静（绝对值 < 0.6% 或没有报价），黄金 > +0.3% |
| `quiet` | 日度波动很轻 | 油、金、科技绝对值都 < 0.4%，美债绝对值 < 2bp，美元绝对值 < 0.25%，且油和科技都有报价 |
| `mixed` | 几条腿方向不一致 | 以上都不是 |

`lead` 是给台面做标题的一句盘面事实，带上较前一交易日的几个关键数字。`read` 是这个形态的固定解释，提醒该优先看哪类标题，不引用某篇具体报道当证据。

另外还有几条自动注意事项：

- 报价在涨，但该通道前几条标题里下跌措辞更多（或相反）：提示标题可能在讲另一个时段。
- WTI 和布伦特一天里方向相反且差距不小：两条油价不要说成一件事。
- 有插件失败：写明个数。

## 报告 JSON

时间都是 Unix 秒。字段名是 camelCase。`version` 来自 crate 版本。

```json
{
  "version": "0.1.0",
  "generatedAt": 1760000000,
  "query": "油价暴涨、科技与黄金下跌，发生了什么",
  "engine": {
    "parallelism": 12,
    "perHost": 4,
    "sources": 24,
    "elapsedMs": 8420,
    "pluginKinds": ["rss", "google_news", "yahoo_quotes", "hn", "exec"]
  },
  "quotes": [
    {
      "symbol": "CL=F",
      "label": "WTI 原油",
      "group": "oil",
      "unit": "price",
      "last": 78.2,
      "prev": 76.4,
      "changePct": 2.36,
      "changeBp": null,
      "asOf": 1760000000,
      "currency": "USD"
    }
  ],
  "brief": {
    "lead": "较前一交易日，WTI 原油 78.20 +2.4%，黄金 2340 −0.6%。",
    "read": "形态对应的那段解释。",
    "regimeId": "mixed",
    "regimeTitle": "几条腿方向不一致",
    "premises": [
      {
        "claim": "油价上涨",
        "subject": "oil",
        "direction": 1,
        "holds": true,
        "observed": 2.36,
        "unit": "pct"
      }
    ],
    "drivers": [
      {
        "lane": "oil",
        "label": "原油与供给",
        "count": 6,
        "score": 4.2,
        "lines": [
          {
            "title": "标题",
            "url": "https://example.com/a",
            "sourceTitle": "BBC Business",
            "published": 1760000000
          }
        ]
      }
    ],
    "caveats": ["这次有 1 个插件没有返回。"]
  },
  "items": [
    {
      "id": "由标题和链接算出的稳定 id",
      "title": "标题",
      "url": "https://example.com/a",
      "summary": "摘要，可能为空",
      "published": 1760000000,
      "publisher": "BBC",
      "sourceTitle": "BBC Business",
      "lanes": ["oil", "geo"],
      "also": ["NYT Business"],
      "score": 1.82
    }
  ],
  "sources": [
    {
      "id": "bbc-business",
      "title": "BBC Business",
      "kind": "rss",
      "ok": true,
      "items": 14,
      "quotes": 0,
      "elapsedMs": 640,
      "error": null,
      "warning": null
    }
  ],
  "ledger": { "added": 18, "total": 120 }
}
```

收益率那一支的 `unit` 是 `"yield"`，`changePct` 通常为空，变动看 `changeBp`。

## 账本

`suyin/data/ledger.jsonl` 一行一条，只追加。id 见过就跳过，所以重复采集不会把同一标题再写一遍。`ledger.added` 是这次新写入的行数，`ledger.total` 是文件里的总行数。

```json
{"id":"…","title":"…","url":"https://…","published":1760000000,"sourceTitle":"BBC Business","lanes":["oil"],"firstSeen":1760001000}
```

删掉这个文件就等于清空记忆。它不是数据库，没有更新和删除。

## 台面怎么用引擎

网页打开时先读 `suyin/data/latest.json`。文件不在，就用打进包里的那一份快照，避免空白页。

点「采集」时，服务端按这个顺序找二进制：

1. `suyin/target/release/suyin`
2. `suyin/target/debug/suyin`

找到之后执行：

```text
suyin collect \
  --config suyin/sources.toml \
  --query "<用户问句>" \
  --ledger suyin/data/ledger.jsonl \
  --out -
```

问句限制 2 到 180 个字符。子进程超时 50 秒，标准输出上限约 12MB。成功后把 JSON 原子写到 `suyin/data/latest.json`（先写临时文件再改名）。

找不到二进制时，台面显示「采集引擎还没准备好。」超时显示「采集超时，可以再试一次。」

台面上的四个预设问句：

| 按钮 | 问句 |
| --- | --- |
| 油价涨、科技黄金跌 | 油价暴涨、科技与黄金下跌，发生了什么 |
| 原油与中东 | 原油 布伦特 霍尔木兹 袭击 供给 |
| 美联储与美债 | 美联储 加息 美债收益率 通胀 |
| 科技与芯片 | 纳斯达克 英伟达 芯片 人工智能 估值 |

只有第一句带方向词，会走出前提卡片。另外三句用来换一组标题和驱动，不核对涨跌。

页底「插件、并发与沉淀」展开后，能看到这次每个源是否返回、条数和耗时。失败的源用错误原文，不再假装它有数据。

## 并发和网络

请求先拿该主机的信号量，再拿全局信号量。顺序不能反，否则两个闸门会互相等待。

HTTP 客户端超时 8 秒，连接超时 4 秒，最多跟随 4 次重定向，接受 gzip 和 brotli。响应超过 1.8MB 直接丢掉。429 和 5xx 会再试一次，间隔 280 毫秒。除此之外的 HTTP 错误不再重试。

User-Agent 用的是常见浏览器串。部分源对默认的库 UA 会直接拒绝。

## 自己加一路源

1. 在 `suyin/sources.toml` 追加一节 `[[source]]`，给一个没人用过的 `id`。
2. `suyin plugins` 确认 `kind` 拼写在列表里。
3. 跑一次 `collect`，在标准错误里看插件数量是否加一，在报告的 `sources` 里看这一节是 `ok` 还是 `error`。
4. 权重先用 1.0。如果它只是补充讨论，降到 0.5 附近，免得盖过通讯社。

不要为了新源去改 `engine.rs`。调度只认识配置文件。新的协议（不是 RSS、不是上面几种 JSON）才需要新的 `kind`，入口在 `suyin/src/plugins.rs` 的 `build`。

## 模块地图

| 文件 | 职责 |
| --- | --- |
| `suyin/src/main.rs` | 命令行。`collect` 把报告打成一行 JSON |
| `suyin/src/engine.rs` | 读配置、调度插件、拼报告 |
| `suyin/src/plugins.rs` | 五种源。Yahoo 报价解析也在这里 |
| `suyin/src/rss.rs` | RSS / Atom 解析 |
| `suyin/src/context.rs` | HTTP、重试、两级并发闸门 |
| `suyin/src/brief.rs` | 打分、折叠、前提、形态、注意事项 |
| `suyin/src/tag.rs` | 主题词表 |
| `suyin/src/store.rs` | JSONL 账本 |
| `suyin/src/config.rs` | TOML 结构和校验 |
| `suyin/src/model.rs` | 对外结构体，serde 输出 camelCase |
| `suyin/src/util.rs` | 标题清洗、token、Jaccard、HTML 去标签 |

## 限制

- Yahoo、Google News、各家 RSS 都可能改版、限流或短暂 5xx。单源失败是预期路径，看报告里的 `sources`，不要只看进程退出码。
- 行情是日线相对前一交易日，不是盘中分时。问句如果在讲「刚刚这一小时」，前提核对会偏。
- 标题的时间、措辞和转载关系都很脏。折叠只能去掉明显的同一件事，去不掉「同一事件的不同说法」。
- 形态是少数价格组合的模板。落进 `mixed` 是正常结果，不是程序没跑完。
- 账本和快照写在本机磁盘。换一台机器不会带着记忆走。
- 引擎不做身份认证，也不该拿去采集需要登录的源。`exec` 会真的启动你写的命令，配置文件等于信任边界。

## 许可

代码目前没有单独的开源许可证。在补上许可证之前，默认保留作者所有权利。
