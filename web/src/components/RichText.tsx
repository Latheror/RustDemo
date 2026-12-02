import { parseInlineMarkdown } from "../lib/validation";

type RichTextProps = {
  text: string;
};

export function RichText({ text }: RichTextProps) {
  return (
    <>
      {parseInlineMarkdown(text).map((token, index) => {
        switch (token.kind) {
          case "bold":
            return <strong key={index}>{token.value}</strong>;
          case "italic":
            return <em key={index}>{token.value}</em>;
          case "code":
            return (
              <code className="inline-code" key={index}>
                {token.value}
              </code>
            );
          case "link":
            return (
              <a
                href={token.href}
                key={index}
                rel="noopener noreferrer"
                target="_blank"
              >
                {token.value}
              </a>
            );
          case "text":
            return <span key={index}>{token.value}</span>;
        }
      })}
    </>
  );
}
