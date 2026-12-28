import { describe, expect, it } from 'vitest';
import { buildDefaultExportFileName } from '../renderer/exportFileName';
import type { OfficialDocumentIR } from '../renderer/types';

function makeIr(partial: Partial<OfficialDocumentIR>): OfficialDocumentIR {
  return {
    schemaVersion: '1.2.0',
    docId: 'doc_test',
    profileId: 'regulation-writing-spec',
    sourceFingerprint: { visibleCharSha256: 'abc', visibleCharCount: 10 },
    userExplicitEditsCount: 0,
    bodyBlocks: [],
    ...partial,
  };
}

describe('buildDefaultExportFileName', () => {
  it('uses originalFileName stem + _端文排版.docx for imported files', () => {
    const ir = makeIr({
      metadata: {
        sourceType: 'docx',
        originalFileName: '员工考勤管理办法.docx',
      },
    });
    expect(buildDefaultExportFileName(ir)).toBe('员工考勤管理办法_端文排版.docx');
  });

  it('strips .doc / .txt / .md extensions and path prefixes cleanly', () => {
    expect(
      buildDefaultExportFileName(
        makeIr({
          metadata: { sourceType: 'doc_converted', originalFileName: 'C:\\制度\\差旅费管理规定.doc' },
        }),
      ),
    ).toBe('差旅费管理规定_端文排版.docx');

    expect(
      buildDefaultExportFileName(
        makeIr({
          metadata: { sourceType: 'txt', originalFileName: '内部审计制度.v2.txt' },
        }),
      ),
    ).toBe('内部审计制度.v2_端文排版.docx');
  });

  it('avoids duplicating _端文排版 suffix when re-exporting an already formatted file', () => {
    const ir = makeIr({
      metadata: {
        sourceType: 'docx',
        originalFileName: '员工考勤管理办法_端文排版.docx',
      },
    });
    expect(buildDefaultExportFileName(ir)).toBe('员工考勤管理办法_端文排版.docx');
  });

  it('falls back to sanitized main_title when pasted from clipboard without originalFileName', () => {
    const ir = makeIr({
      metadata: { sourceType: 'clipboard', originalFileName: null },
      bodyBlocks: [
        {
          id: 'blk_1',
          kind: 'text',
          role: 'main_title',
          content: '关于印发<2026年>财务管理制度/办法的通知',
          confidence: 0.99,
          userConfirmed: false,
        },
      ],
    });
    expect(buildDefaultExportFileName(ir)).toBe('关于印发2026年财务管理制度办法的通知_端文排版.docx');
  });

  it('falls back to 未命名文档_端文排版.docx when neither originalFileName nor main_title exists', () => {
    const ir = makeIr({
      metadata: { sourceType: 'clipboard', originalFileName: null },
      bodyBlocks: [],
    });
    expect(buildDefaultExportFileName(ir)).toBe('未命名文档_端文排版.docx');
  });
});
