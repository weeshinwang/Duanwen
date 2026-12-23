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

export interface InlineSpan {
  start: number;
  end: number;
  kind: 'leadBold' | 'inlineBold' | 'sup' | 'sub';
}

export interface BlockDiagnostic {
  code: string;
  severity: 'warning' | 'info';
  message: string;
}

export interface TextBlock {
  id: string;
  kind: 'text';
  role: BlockRole;
  content: string;
  spans?: InlineSpan[];
  confidence: number;
  userConfirmed: boolean;
  diagnostics?: BlockDiagnostic[];
}

export interface EmbeddedTableBlock {
  id: string;
  kind: 'embedded_table';
  fragmentPath: string;
  rows: number;
  cols: number;
  previewSummary?: string | null;
  normalizeStyle: boolean;
}

export interface EmbeddedImageBlock {
  id: string;
  kind: 'embedded_image';
  assetPath: string;
  widthPx: number;
  heightPx: number;
  fitToTextWidth: boolean;
}

export interface EmbeddedFormulaBlock {
  id: string;
  kind: 'embedded_formula';
  fragmentPath: string;
  previewText?: string | null;
}

export interface RawPassthroughBlock {
  id: string;
  kind: 'raw_passthrough';
  ooxmlTag: string;
  fragmentPath: string;
  relatedAssets: string[];
  summary?: string | null;
}

export interface FooterStampBlock {
  id: string;
  kind: 'footer_stamp';
  enabled: boolean;
  ccOrg?: string | null;
  printingOrg?: string | null;
  printingDate?: string | null;
  insertSectionBreakAfter: boolean;
}

export type BodyBlock =
  | TextBlock
  | EmbeddedTableBlock
  | EmbeddedImageBlock
  | EmbeddedFormulaBlock
  | RawPassthroughBlock
  | FooterStampBlock;

export interface HeaderBlock {
  enabled: boolean;
  templateId?: string | null;
  copyNumber?: string | null;
  securityLevel?: string | null;
  urgency?: string | null;
  issuingOrgBanner?: string | null;
  docNumber?: string | null;
  signatory?: string | null;
}

export interface ExportOptions {
  packageMode: 'merged_single_doc' | 'main_doc_plus_renamed_folder' | 'main_doc_plus_zip' | string;
  emitNativeNumbering: boolean;
  generatePdf: boolean;
  comEnginePriority: 'wps_first' | 'office_first' | string;
}

export interface SourceFingerprint {
  visibleCharSha256: string;
  visibleCharCount: number;
  imageAssetHashes?: string[];
  tableCount?: number;
  formulaCount?: number;
  passthroughNodeCount?: number;
}

export interface ReviewFix {
  fixId: string;
  blockId: string;
  ruleType:
    | 'halfwidth_to_fullwidth_parens'
    | 'doc_year_brackets'
    | 'strip_heading_trailing_punct'
    | 'merge_hard_wrap_line'
    | 'split_heading_and_body'
    | 'renumber_sequence'
    | string;
  beforeText: string;
  afterText: string;
  status: 'pending' | 'accepted' | 'ignored';
}

export interface OfficialDocumentIR {
  schemaVersion: string;
  docId: string;
  profileId: string;
  sourceFingerprint: SourceFingerprint;
  userExplicitEditsCount: number;
  headerBlock?: HeaderBlock;
  bodyBlocks: BodyBlock[];
  reviewFixes?: ReviewFix[];
  exportOptions?: ExportOptions;
}

export interface ProfileSummary {
  profileId: string;
  displayName: string;
  headerBlockDefaultEnabled?: boolean;
  footerStampDefaultEnabled?: boolean;
}

export interface HeaderTemplate {
  id: string;
  name: string;
  issuingOrgBanner: string;
  docNumber: string;
  signatory: string;
}

export interface IngestResult {
  ir: OfficialDocumentIR;
  sessionDir?: string;
}

export interface IntegrityReport {
  visibleCharCount: number;
  verifiedImages: number;
  verifiedTables: number;
  verifiedFormulas: number;
  verifiedPassthroughNodes: number;
}

export interface PdfExportMeta {
  pdfPath: string;
  pageCount: number;
  isOddPages: boolean;
  engineUsed: string;
}

export interface PreviewPagesResult extends PdfExportMeta {
  oddPageWarning?: string | null;
}

export interface ExportResult {
  outputPath: string;
  integrityReport: IntegrityReport;
  pdf?: PdfExportMeta | null;
  pdfDegradedWarning?: string | null;
}

export interface FontCheckItem {
  familyName: string;
  installed: boolean;
  substitutedWarning?: string | null;
}

export interface ComEngineStatus {
  wpsAvailable: boolean;
  officeAvailable: boolean;
  preferredEngine: string;
}

export interface EnvInspectResult {
  fonts: FontCheckItem[];
  allRequiredFontsInstalled: boolean;
  com: ComEngineStatus;
}

export interface FontInstallResult {
  installedFiles: string[];
  inspectAfter: EnvInspectResult;
}

export interface DuanwenApi {
  inspectEnv?(profileId?: string, comEnginePriority?: string): Promise<EnvInspectResult>;
  installUserFonts?(profileId?: string): Promise<FontInstallResult | null>;
  listProfiles?(): Promise<{ presets: ProfileSummary[] }>;
  importProfile?(): Promise<{ profile: ProfileSummary } | null>;
  ingestText(text: string, allowStripLeadingLayoutIndent?: boolean): Promise<IngestResult>;
  ingestFile?(filePath: string, allowStripLeadingLayoutIndent?: boolean): Promise<IngestResult>;
  ingestTxtFile(filePath: string, allowStripLeadingLayoutIndent?: boolean): Promise<IngestResult>;
  pickSourceFile?(): Promise<string | null>;
  pickTxtFile(): Promise<string | null>;
  applyReviewFix?(
    ir: OfficialDocumentIR,
    fixId: string,
    action: 'accept' | 'ignore',
  ): Promise<{ ir: OfficialDocumentIR }>;
  saveProject?(ir: OfficialDocumentIR, sessionDir?: string): Promise<{ outputPath: string } | null>;
  openProject?(): Promise<IngestResult | null>;
  autosaveDraft?(ir: OfficialDocumentIR, sessionDir?: string): Promise<{ skipped?: boolean } | null>;
  checkAutosave?(): Promise<{ hasDraft: boolean }>;
  restoreAutosave?(): Promise<IngestResult | null>;
  discardAutosave?(): Promise<{ discarded: boolean }>;
  setIncognito?(enabled: boolean): Promise<{ incognito: boolean }>;
  previewPages?(ir: OfficialDocumentIR, sessionDir?: string): Promise<PreviewPagesResult>;
  exportDocx(
    ir: OfficialDocumentIR,
    defaultFileName?: string,
    sessionDir?: string,
  ): Promise<ExportResult | null>;
}

declare global {
  interface Window {
    duanwenApi?: DuanwenApi;
  }
}
