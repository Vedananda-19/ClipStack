import {
  AtSign, Bookmark, Braces, Briefcase, Clock, Code2, Coffee, Database, FileText, Files, Folder, GraduationCap, Heart, Image as ImageIcon,
  KeyRound, Link2, Lightbulb, Palette, Phone, Pilcrow, Star, Terminal, User, type LucideIcon,
} from "lucide-react";
import type { Kind } from "../lib/types";

export const kindIcon: Record<Kind, LucideIcon> = {
  text: FileText, rich: Pilcrow, url: Link2, email: AtSign, phone: Phone, color: Palette, code: Code2,
  json: Braces, sql: Database, command: Terminal, image: ImageIcon, files: Files,
};
export const secretIcon = KeyRound;

export const collectionIcons: Record<string, LucideIcon> = {
  folder: Folder, college: GraduationCap, code: Code2, work: Briefcase, person: User, clock: Clock,
  star: Star, heart: Heart, idea: Lightbulb, bookmark: Bookmark, coffee: Coffee, palette: Palette,
};
export const collectionColors = ["#d64545", "#d9730d", "#c29a00", "#2f8f5b", "#1f8a9e", "#3b6fd4", "#8455c7", "#c0468a", "#6b7480"];
export const CollectionIcon = ({ icon, color, size = 15 }: { icon: string; color: string; size?: number }) => {
  const Icon = collectionIcons[icon] ?? Folder;
  return <Icon size={size} color={color} className="shrink-0" />;
};
