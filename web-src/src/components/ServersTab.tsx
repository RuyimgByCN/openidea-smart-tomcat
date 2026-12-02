import { useState } from "react";
import type { I18nStrings } from "../i18n";
import type { TomcatServer } from "../types";

interface Props {
  t: I18nStrings;
  servers: TomcatServer[];
  busy: boolean;
  onDetectServers: () => Promise<void>;
  onAddServer: (path?: string) => Promise<void>;
  onSetDefault: (serverId: string) => Promise<void>;
  onDeleteServer: (serverId: string) => Promise<void>;
}

export function ServersTab({
  t,
  servers,
  busy,
  onDetectServers,
  onAddServer,
  onSetDefault,
  onDeleteServer,
}: Props) {
  const [manualPath, setManualPath] = useState("");

  const handleManualAdd = async () => {
    const trimmed = manualPath.trim();
    if (!trimmed) return;
    await onAddServer(trimmed);
    setManualPath("");
  };

  return (
    <div>
      <div className="action-bar">
        <button className="btn primary" onClick={() => void onDetectServers()} disabled={busy}>
          🔍 {t.serversTab.autoDetect}
        </button>
        <button className="btn" onClick={() => void onAddServer()} disabled={busy}>
          + {t.serversTab.addFolder}
        </button>
      </div>

      <div className="card">
        <div className="input-row" style={{ marginBottom: 10 }}>
          <input
            type="text"
            className="mono"
            placeholder={t.serversTab.addByPath}
            value={manualPath}
            onChange={(e) => setManualPath(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter") void handleManualAdd();
            }}
          />
          <button
            className="btn"
            onClick={() => void handleManualAdd()}
            disabled={busy || !manualPath.trim()}
          >
            {t.serversTab.add}
          </button>
        </div>

        <div className="field-label" style={{ marginBottom: 8 }}>
          {t.serversTab.title} ({servers.length})
        </div>

        {servers.length === 0 ? (
          <div className="empty-state">{t.serversTab.empty}</div>
        ) : (
          servers.map((srv) => (
            <div className="server-card" key={srv.id}>
              <div className="server-meta">
                <div className="server-title">
                  <span>{srv.name}</span>
                  {srv.isDefault ? (
                    <span className="badge running">{t.serversTab.defaultBadge}</span>
                  ) : null}
                  {srv.isTomee ? (
                    <span className="badge debug">{t.serversTab.tomeeBadge}</span>
                  ) : null}
                </div>
                <div className="server-path" title={srv.tomcatHome}>
                  {srv.tomcatHome}
                </div>
                <div className="topbar-sub">
                  {t.serversTab.portsLabel}: HTTP {srv.defaultHttpPort} / Admin {srv.defaultAdminPort}
                </div>
              </div>
              <div className="chip-row">
                {!srv.isDefault ? (
                  <button
                    className="btn sm"
                    onClick={() => void onSetDefault(srv.id)}
                    disabled={busy}
                  >
                    {t.serversTab.setDefault}
                  </button>
                ) : null}
                <button
                  className="btn sm danger"
                  onClick={() => void onDeleteServer(srv.id)}
                  disabled={busy}
                >
                  {t.serversTab.remove}
                </button>
              </div>
            </div>
          ))
        )}
      </div>
    </div>
  );
}
