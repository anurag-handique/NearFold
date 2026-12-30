import { FolderPlus } from "lucide-react";
import type { PrivacyStatus, Root } from "../../bridge/types";
import { count, formatDateTime, formatSize, shortenPath } from "../../shared/format";

type Props = {
  roots: Root[];
  privacy: PrivacyStatus | null;
  busy: boolean;
  onAdd: () => void;
  onScan: (root: Root) => void;
  onRemove: (root: Root) => void;
  onDeleteIndex: () => void;
};

function statusText(root: Root): string {
  if (root.status === "scanning") return "Scanning now";
  if (root.status === "paused") return "Scan paused";
  const files = count(root.files, "file");
  if (root.status === "unavailable") return `Not connected. ${files} from the last scan`;
  if (root.lastScanMs === null) return `Not fully scanned yet. ${files} so far`;
  return `${files}, scanned ${formatDateTime(root.lastScanMs)}`;
}

export function FolderList(props: Props) {
  const { roots, privacy, busy, onAdd, onScan, onRemove, onDeleteIndex } = props;
  return (
    <aside className="folders" aria-label="Folders">
      <div className="folders-head">
        <h2>Folders</h2>
        <button type="button" onClick={onAdd}>
          <FolderPlus size={16} strokeWidth={1.75} aria-hidden="true" />
          Add folder
        </button>
      </div>
      <ul>
        {roots.map((root) => (
          <li key={root.id}>
            <strong title={root.displayPath}>{shortenPath(root.displayPath, 34)}</strong>
            <span className="muted">{statusText(root)}</span>
            <span className="actions">
              <button type="button" className="quiet" disabled={busy} onClick={() => onScan(root)}>
                {root.lastScanMs === null ? "Scan" : "Scan again"}
              </button>
              <button type="button" className="quiet" disabled={busy} onClick={() => onRemove(root)}>
                Remove
              </button>
            </span>
          </li>
        ))}
      </ul>
      <div className="index-info">
        <p className="muted">
          Hidden files and system, program and cache folders are left out. Links are not followed.
        </p>
        {privacy && (
          <p className="muted" title={privacy.indexPath}>
            Index on this PC: {formatSize(privacy.indexBytes)}, not encrypted
          </p>
        )}
        <button type="button" className="danger" onClick={onDeleteIndex}>
          Delete index
        </button>
      </div>
    </aside>
  );
}
