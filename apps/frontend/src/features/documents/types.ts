export const DOCUMENT_KINDS = [
  "receipt",
  "invoice",
  "contract",
  "statement",
  "tax",
  "insurance",
  "other",
] as const;

export type DocumentKind = (typeof DOCUMENT_KINDS)[number];

export interface DocumentInput {
  kind: DocumentKind;
  name: string;
  /** The day on the document itself, as YYYY-MM-DD. */
  documentDate: string;
  note?: string | null;
}

/** A receipt, an invoice, a contract... kept in the library, without its file. */
export interface FinanceDocument extends DocumentInput {
  id: string;
  contentType: string;
  size: number;
  /** The entry it proves. */
  activity?: {
    id: string;
    amount?: string | null;
    currency: string;
    notes?: string | null;
  } | null;
}

export interface DocumentContent {
  contentType: string;
  /** The file, in base64. */
  content: string;
}
