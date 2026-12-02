import { useState } from "react";
import type { I18nStrings } from "../i18n";
import type { LogsResult, SmartTomcatConfig } from "../types";

interface Props {
  t: I18nStrings;
  config: SmartTomcatConfig | null;
  logs: LogsResult | null;
  busy: boolean;
  onReadLogs: (configId: string, file: string, tail: number, clear: boolean) => Promise<void>;
  onCopyText: (text: string) => Promise<void>;
}

export function LogsTab({ t, config, logs, busy, onReadLogs, onCopyText }: Props) {
  const [tail, setTail] = useState(300);
  const [selectedFile, setSelectedFile] = useState("");

  if (!config) {
    return <div className="empty-state">{t.logsTab.noConfig}</div>;
  }

  const files = logs?.files ?? [];
  const activeFile = selectedFile && files.includes(selectedFile) ? selectedFile : (logs?.selectedFile ?? "");
  const lines = (logs?.content ?? "").split("\n");

  return (
    <div>
      <div className="action-bar">
        <select
          style={{ width: "auto", minWidth: 120, maxWidth: "100%", flex: "1 1 140px" }}
          value={activeFile}
          onChange={(e) => {
            setSelectedFile(e.target.value);
            void onReadLogs(config.id, e.target.value, tail, false);
          }}
        >
          {files.length === 0 ? <option value="">—</option> : null}
          {files.map((f) => (
            <option key={f} value={f}>
              {f}
            </option>
          ))}
        </select>

        <select
          style={{ width: "auto" }}
          value={tail}
          onChange={(e) => {
            const next = Number(e.target.value) || 300;
            setTail(next);
            void onReadLogs(config.id, activeFile, next, false);
          }}
        >
          <option value={100}>{t.logsTab.tailLines}: 100</option>
          <option value={300}>{t.logsTab.tailLines}: 300</option>
          <option value={1000}>{t.logsTab.tailLines}: 1000</option>
        </select>

        <button
          className="btn primary"
          onClick={() => void onReadLogs(config.id, activeFile, tail, false)}
          disabled={busy}
        >
          ↻ {t.logsTab.refreshLogs}
        </button>
        <button
          className="btn"
          onClick={() => void onCopyText(logs?.content ?? "")}
          disabled={busy || !logs?.content}
        >
          {t.logsTab.copyLogs}
        </button>
        <button
          className="btn danger"
          onClick={() => void onReadLogs(config.id, activeFile, tail, true)}
          disabled={busy}
        >
          {t.logsTab.clearLogs}
        </button>
      </div>

      {!logs || !logs.content ? (
        <div className="empty-state">{t.logsTab.noLogs}</div>
      ) : (
        <div className="log-box">
          {lines.map((line, i) => {
            const cls =
              /\b(SEVERE|ERROR)\b/.test(line)
                ? "log-line-err"
                : /\b(WARNING|WARN)\b/.test(line)
                  ? "log-line-warn"
                  : /Server startup in/.test(line)
                    ? "log-line-ok"
                    : "";
            return (
              <div key={i} className={cls}>
                {line || " "}
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}
