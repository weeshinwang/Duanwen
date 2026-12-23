export type BlockRole =
  | 'body'
  | 'h1'
  | 'h2'
  | 'h3'
  | 'h4'
  | 'numbered_point'
  | 'dash_point'
  | 'attachment_list'
  | 'figure_caption'
  | 'table_caption'
  | 'doc_type'
  | 'main_title'
  | 'subtitle'
  | 'author_org'
  | 'doc_date_header'
  | 'addressee'
  | 'signature_org'
  | 'signature_date'
  | 'postscript';

export interface TextBlock {
  id: string;
  kind: 'text';
  role: BlockRole;
  content: string;
  confidence: number;
  userConfirmed: boolean;
}

export type BodyBlock = TextBlock | { id: string; kind: string };

export interface SourceFingerprint {
  visibleCharSha256: string;
  visibleCharCount: number;
}

export interface OfficialDocumentIR {
  schemaVersion: string;
  docId: string;
  profileId: string;
  sourceFingerprint: SourceFingerprint;
  userExplicitEditsCount: number;
  bodyBlocks: BodyBlock[];
}

export interface IngestResult {
  ir: OfficialDocumentIR;
}

export interface IntegrityReport {
  visibleCharCount: number;
  verifiedImages: number;
  verifiedTables: number;
  verifiedFormulas: number;
  verifiedPassthroughNodes: number;
}

export interface ExportResult {
  outputPath: string;
  integrityReport: IntegrityReport;
}

export interface DuanwenApi {
  ingestText(text: string, allowStripLeadingLayoutIndent?: boolean): Promise<IngestResult>;
  ingestTxtFile(filePath: string, allowStripLeadingLayoutIndent?: boolean): Promise<IngestResult>;
  pickTxtFile(): Promise<string | null>;
  exportDocx(ir: OfficialDocumentIR, defaultFileName?: string): Promise<ExportResult | null>;
}

declare global {
  interface Window {
    duanwenApi?: DuanwenApi;
  }
}
