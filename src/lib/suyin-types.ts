export type Quote = {
  symbol: string;
  label: string;
  group: string;
  unit: string;
  last: number;
  prev: number | null;
  changePct: number | null;
  changeBp: number | null;
  asOf: number | null;
  currency: string;
};

export type Premise = {
  claim: string;
  subject: string;
  direction: number;
  holds: boolean | null;
  observed: number | null;
  unit: string;
};

export type DriverLine = {
  title: string;
  url: string;
  sourceTitle: string;
  published: number | null;
};

export type Driver = {
  lane: string;
  label: string;
  count: number;
  score: number;
  lines: DriverLine[];
};

export type Brief = {
  lead: string;
  read: string;
  regimeId: string;
  regimeTitle: string;
  premises: Premise[];
  drivers: Driver[];
  caveats: string[];
};

export type PublicItem = {
  id: string;
  title: string;
  url: string;
  summary: string;
  published: number | null;
  publisher: string | null;
  sourceTitle: string;
  lanes: string[];
  also: string[];
  score: number;
};

export type SourceStat = {
  id: string;
  title: string;
  kind: string;
  ok: boolean;
  items: number;
  quotes: number;
  elapsedMs: number;
  error: string | null;
  warning: string | null;
};

export type Report = {
  version: string;
  generatedAt: number;
  query: string;
  engine: {
    parallelism: number;
    perHost: number;
    sources: number;
    elapsedMs: number;
    pluginKinds: string[];
  };
  quotes: Quote[];
  brief: Brief;
  items: PublicItem[];
  sources: SourceStat[];
  ledger: { added: number; total: number };
};

export type CollectResponse =
  | { ok: true; report: Report }
  | { ok: false; error: string };
