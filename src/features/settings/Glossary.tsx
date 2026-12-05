import { invoke } from "@tauri-apps/api/core";
import { useEffect, useState } from "react";
import { errorText } from "../../stores/desktop";

const languages = { zh: "简体中文", en: "英语", ja: "日语", ko: "韩语", fr: "法语", de: "德语", es: "西班牙语" };
interface Term {
  sourceTerm: string;
  targetTerm: string;
  targetLanguage: string;
  enabled: boolean;
}
interface Draft extends Term {
  key: number;
}
let nextKey = 0;
const withKey = (term: Term): Draft => ({ ...term, key: nextKey++ });

export function Glossary() {
  const [terms, setTerms] = useState<Draft[]>();
  const [busy, setBusy] = useState(false);
  const [status, setStatus] = useState("");
  const [error, setError] = useState("");
  useEffect(() => {
    void invoke<Term[]>("glossary").then((rows) => setTerms(rows.map(withKey))).catch((e) => setError(errorText(e)));
  }, []);
  function update(key: number, changes: Partial<Term>) {
    setStatus("");
    setTerms((rows) => rows?.map((row) => row.key === key ? { ...row, ...changes } : row));
  }
  async function save() {
    if (!terms) return;
    setBusy(true);
    setError("");
    try {
      await invoke("save_glossary", { terms: terms.map(({ sourceTerm, targetTerm, targetLanguage, enabled }) => ({ sourceTerm, targetTerm, targetLanguage, enabled })) });
      setStatus("热词已保存");
    } catch (e) {
      setError(errorText(e));
    } finally {
      setBusy(false);
    }
  }
  return (
    <section className="card">
      <h3>百炼热词</h3>
      <p className="muted">启用的热词会随下一次会话发送给百炼。只发送与当前目标语言匹配的条目。</p>
      <fieldset disabled={busy || !terms}>
        {terms?.map((term) => (
          <div key={term.key} className="glossary-row">
            <label>原词<input value={term.sourceTerm} onChange={(e) => update(term.key, { sourceTerm: e.target.value })} /></label>
            <label>译词<input value={term.targetTerm} onChange={(e) => update(term.key, { targetTerm: e.target.value })} /></label>
            <label>目标语言<select value={term.targetLanguage} onChange={(e) => update(term.key, { targetLanguage: e.target.value })}>
              {Object.entries(languages).map(([code, label]) => <option value={code} key={code}>{label}</option>)}
            </select></label>
            <label className="inline-check"><input type="checkbox" checked={term.enabled} onChange={(e) => update(term.key, { enabled: e.target.checked })} />启用</label>
            <button onClick={() => {
              setStatus("");
              setTerms(terms.filter((row) => row.key !== term.key));
            }}>移除</button>
          </div>
        ))}
        <div className="button-row">
          <button onClick={() => {
            setStatus("");
            setTerms([...(terms ?? []), withKey({ sourceTerm: "", targetTerm: "", targetLanguage: "zh", enabled: true })]);
          }}>添加热词</button>
          <button className="primary" onClick={() => void save()}>保存热词</button>
        </div>
      </fieldset>
      {status && <p role="status">{status}</p>}
      {error && <p role="alert">{error}</p>}
    </section>
  );
}
