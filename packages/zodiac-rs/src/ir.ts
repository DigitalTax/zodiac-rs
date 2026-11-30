/** Version of the IR format. `zodiac-rs-codegen` refuses any other. */
export const IR_VERSION = 1;

/** A node of the IR: `t` says what it is, the rest depends on it. See `docs/ir.md`. */
export type Node = { t: string } & Record<string, unknown>;

/** One exported module: what `exportModule` returns and what `zodiac-rs-codegen --ir` reads. */
export interface Ir {
  irVersion: typeof IR_VERSION;
  module: string;
  /** Named schemas shared by reference (`{ t: "ref", name }`). */
  defs: Record<string, Node>;
  schemas: { name: string; node: Node }[];
}
