import { useState } from "react";
import { Check, Copy, Sparkles, X } from "lucide-react";
import { parseInlineTokens, parseMarkdownBlocks } from "../lib/markdown";

interface AiCoachCardProps {
  title?: string;
  subtitle?: string;
  content: string;
  onClose?: () => void;
}

function headingTone(text: string): "accent" | "danger" | "live" | "ap" {
  const lower = text.toLowerCase();
  if (lower.includes("alerta") || lower.includes("error") || lower.includes("riesgo")) {
    return "danger";
  }
  if (lower.includes("objetivo") || lower.includes("veredicto") || lower.includes("meta")) {
    return "live";
  }
  if (lower.includes("resumen") || lower.includes("fase")) {
    return "ap";
  }
  return "accent";
}

function renderInline(text: string) {
  return parseInlineTokens(text).map((tok, idx) => {
    if (tok.type === "bold") {
      return (
        <strong key={idx} className="ai-md-bold">
          {tok.value}
        </strong>
      );
    }
    if (tok.type === "code") {
      return (
        <code key={idx} className="ai-md-code mono">
          {tok.value}
        </code>
      );
    }
    return <span key={idx}>{tok.value}</span>;
  });
}

export function AiCoachCard({
  title = "Briefing del Coach IA",
  subtitle = "Gemini · Basado únicamente en tus datos reales",
  content,
  onClose,
}: AiCoachCardProps) {
  const [copied, setCopied] = useState(false);
  const blocks = parseMarkdownBlocks(content);

  async function handleCopy() {
    try {
      await navigator.clipboard.writeText(content);
      setCopied(true);
      window.setTimeout(() => setCopied(false), 1800);
    } catch {
      // Clipboard API may be blocked in restricted contexts.
    }
  }

  return (
    <section className="ai-coach-card view-enter" aria-label={title}>
      <div className="ai-coach-shimmer" />
      <header className="ai-coach-header">
        <div style={{ display: "flex", alignItems: "center", gap: 10 }}>
          <div className="ai-coach-orb">
            <Sparkles size={16} />
          </div>
          <div>
            <h3 className="ai-coach-title">{title}</h3>
            <span className="mono subtle" style={{ fontSize: 11 }}>
              {subtitle}
            </span>
          </div>
        </div>
        <div style={{ display: "flex", gap: 6 }}>
          <button
            type="button"
            className="btn"
            style={{ padding: "5px 9px", fontSize: 11 }}
            onClick={() => void handleCopy()}
            title="Copiar análisis"
          >
            {copied ? <Check size={13} /> : <Copy size={13} />}
            {copied ? "Copiado" : "Copiar"}
          </button>
          {onClose && (
            <button
              type="button"
              className="btn"
              style={{ padding: "5px 8px" }}
              onClick={onClose}
              title="Cerrar briefing"
              aria-label="Cerrar briefing"
            >
              <X size={13} />
            </button>
          )}
        </div>
      </header>

      <div className="ai-md-body">
        {blocks.map((block, idx) => {
          if (block.type === "heading") {
            const tone = headingTone(block.text);
            return (
              <h4 key={idx} className={`ai-md-heading tone-${tone}`}>
                <span className="ai-md-dot" />
                {renderInline(block.text)}
              </h4>
            );
          }
          if (block.type === "bullet") {
            return (
              <ul key={idx} className="ai-md-list">
                {block.items.map((item, i) => (
                  <li key={i}>{renderInline(item)}</li>
                ))}
              </ul>
            );
          }
          if (block.type === "ordered") {
            return (
              <ol key={idx} className="ai-md-ordered">
                {block.items.map((item, i) => (
                  <li key={i}>{renderInline(item)}</li>
                ))}
              </ol>
            );
          }
          if (block.type === "quote") {
            return (
              <blockquote key={idx} className="ai-md-quote">
                {renderInline(block.text)}
              </blockquote>
            );
          }
          return (
            <p key={idx} className="ai-md-para">
              {renderInline(block.text)}
            </p>
          );
        })}
      </div>
    </section>
  );
}
