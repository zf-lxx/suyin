import { useMemo, useState } from "react";
import { ArrowUpRight, RefreshCw } from "lucide-react";
import { collect } from "@/lib/suyin-api";
import type { PublicItem, Quote, Report } from "@/lib/suyin-types";
import { Button } from "@/components/ui/button";
import { cn } from "@/lib/utils";

const PRESETS = [
  { label: "油价涨、科技黄金跌", query: "油价暴涨、科技与黄金下跌，发生了什么" },
  { label: "原油与中东", query: "原油 布伦特 霍尔木兹 袭击 供给" },
  { label: "美联储与美债", query: "美联储 加息 美债收益率 通胀" },
  { label: "科技与芯片", query: "纳斯达克 英伟达 芯片 人工智能 估值" },
];

const LANES = [
  { id: "all", label: "全部" },
  { id: "oil", label: "原油" },
  { id: "geo", label: "地缘" },
  { id: "rates", label: "利率" },
  { id: "tech", label: "科技" },
  { id: "gold", label: "黄金" },
  { id: "fx", label: "美元" },
  { id: "crypto", label: "加密" },
  { id: "equity", label: "股市" },
];

export function Desk({ initial }: { initial: Report | null }) {
  const [report, setReport] = useState(initial);
  const [query, setQuery] = useState(initial?.query ?? PRESETS[0].query);
  const [busy, setBusy] = useState(false);
  const [error, setError] = useState<string | null>(null);
  const [lane, setLane] = useState("all");
  const [showAll, setShowAll] = useState(false);

  async function run(nextQuery = query) {
    const trimmed = nextQuery.trim();
    if (trimmed.length < 2 || busy) return;
    setBusy(true);
    setError(null);
    setShowAll(false);
    try {
      const result = await collect({ data: { query: trimmed } });
      if (result.ok) {
        setReport(result.report);
        setQuery(result.report.query);
      } else {
        setError(result.error);
      }
    } catch (caught) {
      setError(caught instanceof Error ? caught.message : "采集失败");
    } finally {
      setBusy(false);
    }
  }

  const items = useMemo(() => {
    const rows = report?.items ?? [];
    if (lane === "all") return rows;
    return rows.filter((item) => item.lanes.includes(lane));
  }, [report, lane]);
  const visible = showAll ? items : items.slice(0, 8);

  return (
    <main className="mx-auto w-full max-w-3xl px-4 py-6 sm:px-6 sm:py-10">
      <header className="border-b border-line pb-5">
        <p className="text-xs tracking-widest text-brass">SUYIN</p>
        <h1 className="mt-1 font-serif text-4xl text-bone">溯因</h1>
        <p className="mt-2 max-w-xl text-sm leading-relaxed text-fog">
          先问一句市场发生了什么。行情用来核对涨跌是否成立，标题只用来寻找可能的驱动，两者对不上就明说。
        </p>
      </header>

      <section className="mt-5" aria-label="行情">
        {report && report.quotes.length > 0 ? (
          <div className="rail -mx-4 flex gap-2 overflow-x-auto px-4 pb-1">
            {report.quotes.map((quote) => (
              <button
                key={quote.symbol}
                type="button"
                onClick={() => setLane(laneForGroup(quote.group))}
                className={cn(
                  "min-h-11 min-w-36 shrink-0 rounded-lg border bg-paper px-3 py-2 text-left",
                  lane === laneForGroup(quote.group) && lane !== "all" ? "border-brass" : "border-line",
                )}
              >
                <span className="block text-xs text-fog">{quote.label}</span>
                <span className="mt-1 flex items-baseline justify-between gap-3">
                  <span className="font-serif text-lg tabular-nums">{formatLevel(quote)}</span>
                  <span className={cn("text-sm tabular-nums", toneClass(moveTone(quote)))}>
                    {formatMove(quote)}
                  </span>
                </span>
              </button>
            ))}
          </div>
        ) : (
          <p className="text-sm text-fog">还没有行情。采集一次后，价格会出现在这里。</p>
        )}
        <p className="mt-2 text-xs text-fog">颜色只表示数字涨跌，不表示利好或利空。点一下可筛标题。</p>
      </section>

      <form
        className="mt-6"
        onSubmit={(event) => {
          event.preventDefault();
          void run();
        }}
      >
        <label htmlFor="query" className="text-sm text-fog">
          这次想核对的事
        </label>
        <div className="mt-2 flex flex-col gap-2 sm:flex-row">
          <input
            id="query"
            value={query}
            onChange={(event) => setQuery(event.target.value)}
            maxLength={180}
            className="min-h-11 w-full rounded-lg border border-line bg-panel px-3 text-bone"
          />
          <Button type="submit" disabled={busy || query.trim().length < 2} className="sm:min-w-28">
            <RefreshCw className={cn("size-4", busy && "animate-spin")} />
            {busy ? "采集中" : "采集"}
          </Button>
        </div>
        <div className="mt-3 flex flex-wrap gap-2">
          {PRESETS.map((preset) => (
            <Button
              key={preset.label}
              tone="ghost"
              className="px-3 text-sm"
              onClick={() => {
                setQuery(preset.query);
                void run(preset.query);
              }}
              disabled={busy}
            >
              {preset.label}
            </Button>
          ))}
        </div>
      </form>

      {error ? (
        <p className="mt-4 rounded-lg border border-line bg-paper px-3 py-3 text-sm text-rust" role="alert">
          {error}
        </p>
      ) : null}

      {report ? <Briefing report={report} /> : <Empty onRun={() => void run()} busy={busy} />}

      {report ? (
        <section className="mt-8" aria-label="标题">
          <div className="flex items-end justify-between gap-3">
            <h2 className="font-serif text-2xl">标题</h2>
            <p className="text-xs text-fog">{items.length} 条</p>
          </div>
          <div className="rail mt-3 flex gap-2 overflow-x-auto pb-1">
            {LANES.map((entry) => (
              <button
                key={entry.id}
                type="button"
                onClick={() => {
                  setLane(entry.id);
                  setShowAll(false);
                }}
                className={cn(
                  "min-h-11 shrink-0 rounded-lg border px-3 text-sm",
                  lane === entry.id ? "border-brass bg-panel text-brass" : "border-line text-fog",
                )}
              >
                {entry.label}
              </button>
            ))}
          </div>
          {visible.length === 0 ? (
            <p className="mt-4 text-sm text-fog">这个主题下没有收进前排的标题。</p>
          ) : (
            <ul className="mt-2 divide-y divide-line border-y border-line">
              {visible.map((item) => (
                <ItemRow key={item.id} item={item} />
              ))}
            </ul>
          )}
          {items.length > 8 ? (
            <Button tone="ghost" className="mt-3 w-full" onClick={() => setShowAll((value) => !value)}>
              {showAll ? "收起" : `还有 ${items.length - 8} 条`}
            </Button>
          ) : null}
        </section>
      ) : null}

      <details className="mt-8 rounded-lg border border-line bg-paper px-4 py-2">
        <summary className="min-h-11 py-3 text-sm">插件、并发与沉淀</summary>
        <div className="pb-3 text-sm leading-relaxed text-fog">
          <p>
            源是插件。现在接了 RSS、Google 新闻、Yahoo 行情和 Hacker News，也可以外挂一个命令：它把 JSON
            打到标准输出即可，不必改调度。每次提问会再临时挂上中文、英文两路检索。
          </p>
          <p className="mt-2">
            全局最多 {report?.engine.parallelism ?? 12} 路同时在飞，同一个网站最多 {report?.engine.perHost ?? 4}{" "}
            路。单条响应超过体积上限就丢弃。新标题追加进本地沉淀，重复标题不重写。
          </p>
          {report ? (
            <>
              <p className="mt-3 text-bone">
                这次 {formatSeconds(report.engine.elapsedMs)}，{report.sources.filter((source) => source.ok).length}/
                {report.sources.length} 个插件返回。新沉淀 {report.ledger.added} 条，累计 {report.ledger.total} 条。
              </p>
              <ul className="mt-3 divide-y divide-line border-t border-line">
                {report.sources.map((source) => (
                  <li key={source.id} className="flex items-baseline justify-between gap-3 py-2 text-xs">
                    <span className={source.ok ? "text-bone" : "text-rust"}>
                      {source.title}
                      <span className="ml-2 text-fog">{source.kind}</span>
                    </span>
                    <span className="shrink-0 tabular-nums text-fog">
                      {source.ok ? `${source.items + source.quotes} 条 · ${source.elapsedMs} ms` : source.error}
                    </span>
                  </li>
                ))}
              </ul>
            </>
          ) : null}
        </div>
      </details>
    </main>
  );
}

function Briefing({ report }: { report: Report }) {
  return (
    <section className="mt-8 border-l-2 border-brass pl-4" aria-label="归因">
      <p className="text-xs text-fog">
        {formatCst(report.generatedAt)} 采集 · {report.brief.regimeTitle}
      </p>
      <h2 className="mt-2 font-serif text-2xl leading-snug">{report.brief.lead}</h2>
      {report.brief.premises.length > 0 ? (
        <ul className="mt-4 grid gap-2 sm:grid-cols-3">
          {report.brief.premises.map((premise) => {
            const status = premiseStatus(premise.holds);
            return (
              <li key={premise.claim} className="rounded-lg border border-line bg-paper px-3 py-3">
                <p className="text-sm">{premise.claim}</p>
                <p className={cn("mt-1 text-sm", toneClass(status.tone))}>
                  {status.label}
                  {premise.observed != null ? ` · ${formatObserved(premise.observed, premise.unit)}` : ""}
                </p>
              </li>
            );
          })}
        </ul>
      ) : null}
      <p className="mt-4 text-sm leading-relaxed text-fog">{report.brief.read}</p>
      {report.brief.drivers.length > 0 ? (
        <div className="mt-5 grid gap-3">
          {report.brief.drivers.map((driver) => (
            <article key={driver.lane} className="rounded-lg bg-paper px-3 py-3">
              <h3 className="text-sm text-bone">
                {driver.label}
                <span className="ml-2 text-fog">{driver.count} 条</span>
              </h3>
              <ul className="mt-2 space-y-2">
                {driver.lines.map((line) => (
                  <li key={line.url}>
                    <a
                      href={line.url}
                      target="_blank"
                      rel="noreferrer"
                      className="text-sm leading-relaxed text-bone"
                    >
                      {line.title}
                    </a>
                    <p className="text-xs text-fog">
                      {line.sourceTitle}
                      {line.published ? ` · ${formatCst(line.published)}` : ""}
                    </p>
                  </li>
                ))}
              </ul>
            </article>
          ))}
        </div>
      ) : null}
      <ul className="mt-4 space-y-1">
        {report.brief.caveats.map((caveat) => (
          <li key={caveat} className="text-xs leading-relaxed text-fog">
            {caveat}
          </li>
        ))}
      </ul>
    </section>
  );
}

function ItemRow({ item }: { item: PublicItem }) {
  const source = item.publisher || item.sourceTitle;
  return (
    <li className="py-3">
      <a href={item.url} target="_blank" rel="noreferrer" className="group flex items-start justify-between gap-3">
        <span className="text-sm leading-relaxed">{item.title}</span>
        <ArrowUpRight className="mt-1 size-4 shrink-0 text-fog" />
      </a>
      <p className="mt-1 text-xs text-fog">
        {source} · {formatCst(item.published)}
        {item.also.length > 0 ? ` · 另见 ${item.also.join("、")}` : ""}
      </p>
    </li>
  );
}

function Empty({ onRun, busy }: { onRun: () => void; busy: boolean }) {
  return (
    <section className="mt-8 rounded-lg border border-line bg-paper px-4 py-6">
      <h2 className="font-serif text-2xl">还没有一份对照</h2>
      <p className="mt-2 text-sm leading-relaxed text-fog">
        用上面的问句采集一次。会同时拉行情和多路新闻，再告诉你哪些前提成立。
      </p>
      <Button className="mt-4" onClick={onRun} disabled={busy}>
        开始采集
      </Button>
    </section>
  );
}

function premiseStatus(holds: boolean | null): { label: string; tone: MoveTone } {
  if (holds === true) return { label: "方向成立", tone: "up" };
  if (holds === false) return { label: "与盘面不符", tone: "down" };
  return { label: "幅度不明显", tone: "flat" };
}

type MoveTone = "up" | "down" | "flat";

function moveTone(quote: Quote): MoveTone {
  const value = quote.unit === "yield" ? (quote.changeBp ?? 0) : (quote.changePct ?? 0);
  const dead = quote.unit === "yield" ? 1 : 0.15;
  if (Math.abs(value) < dead) return "flat";
  return value > 0 ? "up" : "down";
}

function toneClass(tone: MoveTone) {
  if (tone === "up") return "text-brass";
  if (tone === "down") return "text-rust";
  return "text-fog";
}

function formatLevel(quote: Quote) {
  if (quote.unit === "yield") return quote.last.toFixed(2);
  if (quote.last >= 1000) return withCommas(Math.round(quote.last));
  return quote.last.toFixed(2);
}

function withCommas(value: number) {
  return String(value).replace(/\B(?=(\d{3})+(?!\d))/g, ",");
}

function laneForGroup(group: string) {
  if (group === "metal") return "gold";
  return LANES.some((entry) => entry.id === group) ? group : "all";
}

function formatMove(quote: Quote) {
  if (quote.unit === "yield" && quote.changeBp != null) {
    return `${quote.changeBp > 0 ? "+" : ""}${quote.changeBp.toFixed(0)}bp`;
  }
  if (quote.changePct == null) return "—";
  return `${quote.changePct > 0 ? "+" : ""}${quote.changePct.toFixed(1)}%`;
}

function formatObserved(value: number, unit: string) {
  if (unit === "bp") return `${value > 0 ? "+" : ""}${value.toFixed(0)}bp`;
  return `${value > 0 ? "+" : ""}${value.toFixed(1)}%`;
}

function formatSeconds(ms: number) {
  return `${(ms / 1000).toFixed(1)} 秒`;
}

function formatCst(unix: number | null) {
  if (!unix) return "时间不详";
  const shifted = new Date(unix * 1000 + 8 * 3600 * 1000);
  const month = shifted.getUTCMonth() + 1;
  const day = shifted.getUTCDate();
  const hours = String(shifted.getUTCHours()).padStart(2, "0");
  const minutes = String(shifted.getUTCMinutes()).padStart(2, "0");
  return `${month}月${day}日 ${hours}:${minutes}`;
}
