import { Mark } from "../../shared/Mark";
import { PRODUCT_NAME } from "../../shared/product";

/** The mark, the name, and a line under them: how every empty chat begins. */
export function Greeting({ line }: { line: string }) {
  return (
    <div className="greeting">
      <p className="greeting-brand">
        <Mark />
        {PRODUCT_NAME}
      </p>
      <h2>{line}</h2>
    </div>
  );
}
