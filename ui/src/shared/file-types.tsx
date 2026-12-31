import {
  File,
  FileArchive,
  FileCode,
  FileMusic,
  FileSpreadsheet,
  FileText,
  FileVideoCamera,
  Image,
  Presentation,
  type LucideIcon,
} from "lucide-react";

type FileType = { id: string; label: string; one: string; icon: LucideIcon; extensions: readonly string[] };

/** The type filter. A file's type comes from its extension here; `getUnexpectedType` looks inside. */
export const FILE_TYPES: readonly FileType[] = [
  { id: "pdf", label: "PDF documents", one: "PDF document", icon: FileText, extensions: ["pdf"] },
  {
    id: "word",
    label: "Word documents",
    one: "Word document",
    icon: FileText,
    extensions: ["docx", "doc", "docm", "dotx", "odt", "rtf"],
  },
  {
    id: "sheet",
    label: "Spreadsheets",
    one: "Spreadsheet",
    icon: FileSpreadsheet,
    extensions: ["xlsx", "xls", "xlsm", "xlsb", "ods", "csv", "tsv"],
  },
  {
    id: "slides",
    label: "Presentations",
    one: "Presentation",
    icon: Presentation,
    extensions: ["pptx", "ppt", "pptm", "ppsx", "odp"],
  },
  { id: "text", label: "Text", one: "Text file", icon: FileText, extensions: ["txt", "md", "log"] },
  {
    id: "image",
    label: "Images",
    one: "Image",
    icon: Image,
    extensions: ["jpg", "jpeg", "png", "gif", "bmp", "webp", "tif", "tiff", "heic", "svg", "ico", "avif", "raw", "psd"],
  },
  {
    id: "audio",
    label: "Audio",
    one: "Audio",
    icon: FileMusic,
    extensions: ["mp3", "wav", "flac", "m4a", "aac", "ogg", "opus", "wma"],
  },
  {
    id: "video",
    label: "Video",
    one: "Video",
    icon: FileVideoCamera,
    extensions: ["mp4", "mkv", "mov", "avi", "wmv", "webm", "m4v", "mpg", "mpeg"],
  },
  {
    id: "archive",
    label: "Archives",
    one: "Archive",
    icon: FileArchive,
    extensions: ["zip", "rar", "7z", "tar", "gz", "bz2", "xz", "iso", "cab"],
  },
  {
    id: "code",
    label: "Code and configuration",
    one: "Code or configuration",
    icon: FileCode,
    extensions: [
      ..."c h cpp hpp cs java kt py js jsx mjs ts tsx rs go rb php swift sql sh ps1 bat cmd".split(" "),
      ..."html css scss vue json yml yaml toml xml ini cfg conf env gradle properties".split(" "),
    ],
  },
];

const byExtension = new Map(
  FILE_TYPES.flatMap((type) => type.extensions.map((extension) => [extension, type] as const)),
);

export function FileIcon({ extension, large }: { extension: string; large?: boolean }) {
  const type = byExtension.get(extension) ?? { icon: File };
  return <type.icon className={large ? "icon icon-title" : "icon"} aria-hidden />;
}

export function fileTypeId(extension: string): string | undefined {
  return byExtension.get(extension)?.id;
}

export function fileTypeName(extension: string): string {
  const known = byExtension.get(extension)?.one;
  if (known) return known;
  return extension ? `${extension.toUpperCase()} file` : "File";
}
