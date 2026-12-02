import { avatarPalette, initials } from "../lib/validation";

type AvatarProps = {
  nickname: string;
  size?: "sm" | "md" | "lg";
  online?: boolean;
};

export function Avatar({ nickname, size = "md", online }: AvatarProps) {
  const palette = avatarPalette(nickname);
  return (
    <span
      className={`avatar avatar-${size} avatar-palette-${palette}`}
      aria-label={`${nickname}${online ? ", online" : ""}`}
      role="img"
    >
      {initials(nickname)}
      {online && <span className="avatar-presence" aria-hidden="true" />}
    </span>
  );
}
