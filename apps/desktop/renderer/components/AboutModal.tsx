import React from 'react';

interface AboutModalProps {
  open: boolean;
  onClose: () => void;
}

export function AboutModal({ open, onClose }: AboutModalProps) {
  if (!open) {
    return null;
  }

  return (
    <div
      role="dialog"
      aria-modal="true"
      aria-label="关于端文"
      className="fixed inset-0 z-30 flex items-center justify-center bg-[#1E293B]/45 p-6"
    >
      <div className="w-full max-w-lg rounded border border-[#CBD5E1] bg-white p-6">
        <div className="mb-4 overflow-hidden rounded border border-[#CBD5E1] bg-white p-3">
          <img
            src="./brand/duanwen-lockup-light-16x9.png"
            alt="端文（Duanwen）横版品牌标识"
            className="mx-auto h-36 w-auto object-contain"
          />
        </div>
        <div className="space-y-2 text-xs leading-6 text-[#334155]">
          <div className="flex items-center justify-between border-b border-[#CBD5E1] pb-2">
            <span className="text-sm font-semibold text-[#1E293B]">端文（Duanwen）v1.0.0</span>
            <span className="rounded border border-[#CBD5E1] bg-[#FAF9F6] px-2 py-0.5 text-[11px] text-[#1E293B]">
              离线公文排版桌面版
            </span>
          </div>
          <p>严格遵循内容零增删红线，仅对版面格式与结构样式进行自动化编排，导出前自动执行全量内容完整性核验。</p>
          <ul className="list-disc space-y-1 pl-4">
            <li>纯本地离线运行，零外部网络请求，支持无痕模式退出清痕</li>
            <li>免管理员权限安装与绿色便携运行，不捆绑任何商业字体文件</li>
            <li>内置企业内部报告（BY/XZ-41-A-2020）与党政机关公文（GB/T 9704-2012）双规范</li>
          </ul>
        </div>
        <div className="mt-5 flex justify-end">
          <button
            type="button"
            onClick={onClose}
            className="min-w-[84px] rounded bg-[#1E293B] px-4 py-1.5 text-xs font-medium text-white hover:bg-[#334155]"
          >
            关闭
          </button>
        </div>
      </div>
    </div>
  );
}
