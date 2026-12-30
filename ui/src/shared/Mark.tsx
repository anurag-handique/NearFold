/** The Nearfold mark, from docs/design/nearfold-mark.svg, in the current accent colour. */
export function Mark() {
  return (
    <svg className="mark" viewBox="0 0 32 32" aria-hidden="true">
      <path className="mark-strip" d="M4 4h8v24H4z" />
      <path className="mark-strip" d="M20 4h8v24h-8z" />
      <path className="mark-fold" d="M4 4h8l16 24h-8z" />
    </svg>
  );
}
