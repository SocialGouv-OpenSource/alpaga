// Zone de saisie unique : la même pour le canal et pour le fil de discussion.
// Barre de mise en forme à la Mattermost : le texte reste du Markdown, que le
// moteur envoie aussi en HTML pour les autres clients (Tchap, Element).

import {
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from "react";
import {
  correctedCodeBefore,
  emojiCodeBefore,
  emojiQuery,
  keyboardEmojiForCode,
  loadEmoji,
  reactionShortcut,
  rememberEmoji,
  toned,
  type Emoji,
} from "../lib/emoji";
import { commandOptions, commandQuery, commandText, type Command } from "../lib/commands";
import { emoticonBefore } from "../lib/emoticones";
import { backToComposer, focusPanelComposer } from "../lib/focus";
import { quotePreview } from "../lib/format";
import { channelQuery, distinctLabel, distinctPerson, mentionQuery, mentionRanges, type MentionRef } from "../lib/mentions";
import { toggleReaction } from "../lib/reactions";
import { nextLine } from "../lib/nextLine";
import { insertion, inFence, linkPaste, richPaste } from "../lib/richPaste";
import {
  announce,
  askSendLater,
  canSendLater,
  addMention,
  channelLink,
  attachFiles,
  cancelEdit,
  cancelReply,
  editLast,
  getState,
  lastMessage,
  loadMentionable,
  loadUploadLimit,
  noteTyping,
  openModal,
  saveEdit,
  replyToLast,
  setDraft,
  setEditText,
  sendingText,
  stopTyping,
  useStore,
} from "../lib/store";
import { formatMib } from "../lib/uploads";
import { pickFiles } from "../mobile/attach";
import { openSheet } from "../mobile/nav";
import { IS_ANDROID, IS_MOBILE } from "../mobile/platform";
import { EmojiPicker } from "./EmojiPickerLazy";
import {
  IconAlert,
  IconAt,
  IconCheck,
  IconClip,
  IconMic,
  IconPoll,
  IconClose,
  IconCode,
  IconLink,
  IconList,
  IconListOrdered,
  IconPen,
  IconQuote,
  IconQuoteReply,
  IconClock,
  IconSend,
  IconSmile,
} from "./icons";
import { ChannelSuggestions, useChannelOptions, type ChannelOption } from "./ChannelSuggestions";
import { CommandSuggestions } from "./CommandSuggestions";
import { EmojiSuggestions, useEmojiOptions } from "./EmojiSuggestions";
import { AbsentNotice } from "./AbsentNotice";
import { MentionMirror } from "./MentionMirror";
import { MentionList, mentionOptionId, useMentionOptions, type MentionOption } from "./Mentions";
import { ComposerPreview } from "./LinkPreviews";
import { ComposerFiles } from "./Uploads";
import { canRecordVoice, VoiceRecorder } from "./VoiceRecorder";
import { isolated } from "./ui";
import { IS_MAC } from "./Navigation";

interface Props {
  draftKey: string;
  label: string;
  placeholder: string;
  onSend?: (body: string) => void;
  /** Donne le focus quand cette valeur change (changement de canal, ouverture d'un fil). */
  focusKey?: string;
  /** Timeline de la zone de saisie : mentions des membres du canal, modification de ses messages (flèche du haut). */
  roomId?: string;
  threadRoot?: string | null;
  /** Modification sur place d'un message, au bureau : la zone de saisie remplace son texte. */
  inPlace?: boolean;
}

/** Écran tactile : Entrée va à la ligne (bouton Envoyer) et le clavier ne s’ouvre pas d’office. */
const TOUCH = typeof matchMedia !== "undefined" && matchMedia("(pointer: coarse)").matches;

/** Raccourci affiché dans les infobulles, selon le système. */
const keys = (mac: string, other: string) => (IS_MAC ? mac : other);

/** Téléphone (#369) : la mise en forme reste ouverte d'un message à l'autre, jusqu'à ce qu'on la ferme. */
let formatOpen = false;

/** Aucune mention : la même liste à chaque rendu. */
const NO_MENTIONS: MentionRef[] = [];

/**
 * Fait défiler la zone de saisie jusqu’au curseur, s’il est sous le bord : le navigateur ne le fait
 * pas pour un texte que l’app insère. Une copie de la zone mesure la hauteur du texte d’avant.
 */
function showCaret(el: HTMLTextAreaElement) {
  const copy = el.cloneNode() as HTMLTextAreaElement;
  copy.removeAttribute("id");
  copy.value = el.value.slice(0, el.selectionEnd);
  copy.style.cssText = `position: absolute; visibility: hidden; min-height: 0; height: 0; width: ${el.offsetWidth}px`;
  el.after(copy);
  const bottom = copy.scrollHeight;
  copy.remove();
  if (bottom > el.scrollTop + el.clientHeight) el.scrollTop = bottom - el.clientHeight;
}

export function Composer({
  draftKey,
  label,
  placeholder,
  onSend,
  focusKey,
  roomId,
  threadRoot = null,
  inPlace = false,
}: Props) {
  const draft = useStore((s) => s.drafts[draftKey] ?? "");
  const later = useStore((s) => canSendLater(s, draftKey));
  // Modification d'un de ses messages : sur place au bureau ; sur téléphone, dans la zone
  // du bas, où son texte prend la place du brouillon, qui attend.
  const editing = useStore((s) => (inPlace || IS_MOBILE ? s.editing[draftKey] : undefined));
  // Réponse citée en préparation (#603) : pas dans la modification sur place.
  const replying = useStore((s) => (inPlace ? undefined : s.replying[draftKey]));
  const maybeSent = useStore((s) => !inPlace && !!s.maybeSent[draftKey]);
  /** Mentions choisies du brouillon, ou du message modifié : en étiquettes dans la zone (#552). */
  const mentionRefs = useStore((s) => (editing ? editing.mentions : s.mentionRefs[draftKey]) ?? NO_MENTIONS);
  const value = editing ? editing.text : draft;
  // Zone de saisie d’un canal, hors fil et hors modification : elle dit aux autres qu’on écrit,
  // et montre qui écrit (#605). `m.typing` vaut pour tout le salon, sans distinguer les fils.
  const live = roomId && !threadRoot && !inPlace ? roomId : null;
  const writers = useStore((s) => (live ? s.typing[live] : undefined));
  // Messages qui attendent leur tour (#1631) : dans un fil aussi, chacun sous sa zone de saisie.
  const sending = useStore((s) => (inPlace ? 0 : (s.sending[draftKey] ?? 0)));
  useEffect(() => (live ? () => stopTyping(live) : undefined), [live]);
  const setValue = (next: string) => (editing ? setEditText(draftKey, next) : setDraft(draftKey, next));
  const ref = useRef<HTMLTextAreaElement>(null);
  /** Bouton « Insérer un emoji » : le focus y revient quand Échap ferme le sélecteur, au téléphone. */
  const emojiButton = useRef<HTMLButtonElement>(null);
  const id = useId();

  // Raccourcis d’emoji (#258) : « :) » devient 🙂 dès le blanc tapé après lui, ou à l’envoi
  // s’il finit le message. Retour arrière juste après rend le texte tapé, qui reste tel quel.
  const emoticons = useStore((s) => s.emoticons);
  // « ⌘ Entrée envoie le message » (#650) : Entrée seule passe alors à la ligne.
  const sendWithModifier = useStore((s) => s.sendWithModifier);
  /** La dernière transformation, que Retour arrière peut défaire. */
  const converted = useRef<{ at: number; emoji: string; text: string } | null>(null);
  /** Le raccourci rendu par Retour arrière : l’envoi ne le transforme pas. */
  const kept = useRef<{ at: number; text: string } | null>(null);
  /**
   * Le code « :nom » en cours de frappe, tel que tapé : le clavier du téléphone peut le
   * corriger, ou le remplacer par son propre emoji, juste avant le deux-points final (#227).
   * `erased` : le clavier vient d’en effacer le mot d’un coup, comme Gboard avant d’insérer.
   */
  const typedCode = useRef<{ start: number; query: string; erased: boolean } | null>(null);
  /** Changement en cours par `retype` : onChange ne le retransforme pas. */
  const retyping = useRef(false);
  /** Le dernier collage mis en forme : la saisie avant et après, et son texte brut (#1775). */
  const richPasted = useRef<{ before: string; after: string; from: number; to: number; text: string } | null>(null);
  /** ⌘⇧V, Ctrl Maj V vient d’être tapé : le collage qui suit reste brut (#1775). */
  const pastePlain = useRef(false);

  // Fichiers joints (#146) : dans un canal ou un fil, pas pendant une modification.
  const canAttach = Boolean(roomId) && !inPlace && !editing;
  const files = useStore((s) => s.composerFiles[draftKey]);
  const limit = useStore((s) => s.uploadLimit);
  const ready = files?.some((f) => f.state === "ready") ?? false;
  /** Fichiers en cours d’envoi : le texte partira après eux. */
  const busy = files?.some((f) => f.state === "sending") ?? false;
  const fileInput = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (canAttach) void loadUploadLimit();
  }, [canAttach]);

  // Mentions (#22) : liste des membres quand un « @ » en début de mot précède le curseur.
  const [cursor, setCursor] = useState(0);
  const [focused, setFocused] = useState(false);
  /** Début de la mention fermée par Échap : la liste ne revient qu’avec une autre. */
  const [dismissed, setDismissed] = useState<number | null>(null);
  const [selected, setSelected] = useState(0);
  const token = roomId && focused && cursor >= 0 ? mentionQuery(value, cursor) : null;
  const { options, direct } = useMentionOptions(roomId, token ? token.query : null);
  // Canaux (#1812) : leur liste quand un « # » en début de mot est suivi d’une lettre.
  const channelToken = !token && roomId && focused && cursor >= 0 ? channelQuery(value, cursor) : null;
  const channelOptions = useChannelOptions(channelToken ? channelToken.query : null);
  // Codes « :nom: » (#286) : liste d’emojis quand un « : » en début de mot précède deux
  // lettres au moins, comme dans Mattermost. Une mention passe avant.
  const emojiToken = !token && !channelToken && focused && cursor >= 0 ? emojiQuery(value, cursor) : null;
  const { options: emojis, all: emojiList } = useEmojiOptions(emojiToken ? emojiToken.query : null);
  // Commandes « / » (#742) : la liste tant que le premier mot du message se tape.
  const commandTyped =
    !token && !channelToken && !emojiToken && roomId && !editing && focused && cursor >= 0 ? commandQuery(value, cursor) : null;
  const commandToken = commandTyped === null ? null : { start: 0, query: commandTyped };
  const commands = useMemo(() => (commandTyped === null ? [] : commandOptions(commandTyped)), [commandTyped]);
  /** Ce qui se tape depuis « @ », « # », « : » ou « / », avec sa liste. */
  const typing = token ?? channelToken ?? emojiToken ?? commandToken;
  const open = !!token && dismissed !== token.start && options.length > 0;
  const channelOpen = !!channelToken && dismissed !== channelToken.start && channelOptions.length > 0;
  const emojiOpen = !!emojiToken && dismissed !== emojiToken.start && emojis.length > 0;
  const commandOpen = !!commandToken && dismissed !== commandToken.start && commands.length > 0;
  const suggesting = open || channelOpen || emojiOpen || commandOpen;
  const count = open ? options.length : channelOpen ? channelOptions.length : emojiOpen ? emojis.length : commands.length;
  const active = Math.min(selected, count - 1);
  const listId = `${id}-mentions`;
  const channelListId = `${id}-canaux`;
  const emojiListId = `${id}-emojis`;
  const commandListId = `${id}-commandes`;
  const shownList = open ? listId : channelOpen ? channelListId : emojiOpen ? emojiListId : commandListId;
  const mentioning = !!token;
  /** Sélecteur d’emoji ouvert. */
  const [picking, setPicking] = useState(false);
  /** Message vocal en cours d’enregistrement (#964). */
  const [recording, setRecording] = useState(false);
  /** Téléphone (#369) : la rangée de mise en forme, sous la barre, qu'ouvre « Aa ». */
  const [formatting, setFormatting] = useState(formatOpen);
  const formatId = `${id}-format`;

  useEffect(() => setSelected(0), [typing?.start, typing?.query]);
  useEffect(() => {
    if (dismissed !== null && typing?.start !== dismissed) setDismissed(null);
  }, [typing?.start, dismissed]);
  // Un changement de membres pendant la frappe fait relire la liste ouverte.
  const membersVersion = useStore((s) => s.membersVersion);
  useEffect(() => {
    if (roomId && mentioning) void loadMentionable(roomId);
  }, [roomId, mentioning, membersVersion]);
  // Téléphone : la liste tient entre l'en-tête de l'écran et la zone de saisie, et défile
  // au-delà. Clavier ouvert, la place manque : sans cela, son haut, avec les premiers noms,
  // sortirait de l'écran.
  useLayoutEffect(() => {
    const composer = ref.current?.closest<HTMLElement>(".composer");
    const layer = composer?.closest<HTMLElement>(".m-layer");
    if (!suggesting || !composer || !layer) return;
    const fit = () => {
      const screen = layer.getBoundingClientRect().top;
      const head = layer.querySelector(".m-head, .rhs-head")?.getBoundingClientRect().bottom ?? screen;
      // 6 px entre la liste et la zone de saisie, 6 px au-dessus de la liste.
      const limit = composer.getBoundingClientRect().top - 12;
      // Sous l'en-tête. S'il y reste moins de 120 px (paysage, clavier ouvert), la liste passe
      // par-dessus l'en-tête, sans dépasser le haut de l'écran.
      const height = Math.max(limit - head, Math.min(120, limit - screen));
      composer.style.setProperty("--mention-max", `${Math.round(height)}px`);
    };
    fit();
    const resized = new ResizeObserver(fit);
    resized.observe(layer);
    resized.observe(composer);
    return () => {
      resized.disconnect();
      composer.style.removeProperty("--mention-max");
    };
  }, [suggesting]);
  useEffect(() => {
    if (suggesting) document.getElementById(mentionOptionId(shownList, active))?.scrollIntoView({ block: "nearest" });
  }, [suggesting, active, shownList]);

  /** Curseur dans le texte ; -1 pendant une sélection, qui n’ouvre pas la liste. */
  const track = (el: HTMLTextAreaElement) => setCursor(el.selectionStart === el.selectionEnd ? el.selectionEnd : -1);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    el.style.height = "auto";
    el.style.height = `${Math.min(el.scrollHeight + 2, 240)}px`;
  }, [value]);

  useEffect(() => {
    if (focusKey !== undefined && !TOUCH) ref.current?.focus();
  }, [focusKey]);

  // Modification qui commence : focus et curseur à la fin, au doigt aussi (on vient de la
  // demander). Sur place, le message vient à l'écran (flèche du haut).
  const editedId = editing?.eventId;
  useEffect(() => {
    const el = ref.current;
    if (!editedId || !el) return;
    if (inPlace) el.closest(".msg")?.scrollIntoView({ block: "nearest" });
    el.focus({ preventScroll: inPlace });
    el.setSelectionRange(el.value.length, el.value.length);
    setCursor(el.value.length);
  }, [editedId, inPlace]);

  // Téléphone : la modification se fait en bas, le message visé reste à l'écran. Le clavier
  // qui s'ouvre raccourcit la liste, ancrée en bas : sans cela, il l'emporterait hors de vue.
  useEffect(() => {
    if (!editedId || inPlace) return;
    const target = () => ref.current?.closest(".m-layer")?.querySelector<HTMLElement>(".msg.editing");
    const list = target()?.closest<HTMLElement>(".scroller, .rhs-list");
    if (!list) return;
    const show = () => target()?.scrollIntoView({ block: "nearest" });
    show();
    const resized = new ResizeObserver(show);
    resized.observe(list);
    return () => resized.disconnect();
  }, [editedId, inPlace]);

  const selection = () => {
    const el = ref.current;
    return { a: el?.selectionStart ?? value.length, b: el?.selectionEnd ?? value.length };
  };

  const replace = (next: string, start: number, end = start) => {
    // Le focus tout de suite, pendant le geste : iOS n'ouvre le clavier qu'à cette condition.
    // Sans cela, clavier fermé, le bouton « @ » n'ouvrait ni le clavier ni la liste des mentions.
    ref.current?.focus({ preventScroll: true });
    setValue(next);
    setCursor(start === end ? start : -1);
    requestAnimationFrame(() => {
      ref.current?.focus();
      ref.current?.setSelectionRange(start, end);
    });
  };

  /**
   * Remplace `from`–`to` par `text` pendant la frappe : tout de suite, curseur compris, car
   * la frappe continue (un curseur remis à l’image suivante renverrait les lettres en arrière).
   * Par l’édition du navigateur, comme une frappe : le clavier d’iOS voit le changement et
   * oublie le mot remplacé dans sa barre de suggestions (#298). Son événement « input »
   * passe par onChange, qui ne le retransforme pas (`retyping`).
   * React ne touche plus au champ, qui a déjà la bonne valeur.
   */
  const retype = (el: HTMLTextAreaElement, from: number, to: number, text: string, caret = from + text.length) => {
    el.setSelectionRange(from, to);
    retyping.current = true;
    try {
      // Refusée hors du champ qui a le focus : la valeur s’écrit alors directement.
      const edit = () => (text ? document.execCommand("insertText", false, text) : document.execCommand("delete"));
      if (document.activeElement !== el || !edit()) {
        el.setRangeText(text, from, to, "end");
      }
    } finally {
      retyping.current = false;
    }
    el.setSelectionRange(caret, caret);
    setValue(el.value);
    setCursor(caret);
    typedCode.current = null;
  };

  /**
   * Un tableau ou un texte mis en forme, collé, devient du Markdown (#1775). Une annulation rend
   * le texte brut (`undoRich`), une seconde l’enlève. Pas en deux insertions à la suite : sur Mac,
   * WebKit confie ses annulations au système, qui réunit celles d’un même geste, et une seule
   * enlèverait tout.
   */
  const pasteRich = (el: HTMLTextAreaElement, html: string, text: string) => {
    const { selectionStart: from, selectionEnd: to, value: before } = el;
    const rich = inFence(before.slice(0, from)) ? null : richPaste(html);
    if (!rich) return false;
    retype(el, from, to, insertion(rich, before.slice(0, from), before.slice(to)));
    richPasted.current = text ? { before, after: el.value, from, to, text } : null;
    if (live && !editing) noteTyping(live, el.value);
    return true;
  };

  /** Une adresse collée sur un texte choisi en fait un lien (#2005). Une annulation rend le texte. */
  const pasteLink = (el: HTMLTextAreaElement, text: string) => {
    const { selectionStart: from, selectionEnd: to, value: before } = el;
    // Une mention choisie porte déjà son lien.
    if (from === to || mentionRanges(before, mentionRefs).some(([start, end]) => start < to && from < end)) return false;
    const link = linkPaste(text, before.slice(0, from), before.slice(from, to), before.slice(to));
    if (!link) return false;
    retype(el, from, to, link);
    richPasted.current = null;
    if (live && !editing) noteTyping(live, el.value);
    return true;
  };

  /** Une annulation vient d’enlever le collage mis en forme : son texte brut prend la place. */
  const undoRich = (el: HTMLTextAreaElement, previous: string) => {
    const pasted = richPasted.current;
    // La même saisie avant et après l’annulation : sinon, elle a défait autre chose.
    if (!pasted || previous !== pasted.after || el.value !== pasted.before) return;
    richPasted.current = null;
    // À l’image suivante : l’annulation est finie, même si elle défait aussi la frappe d’avant.
    requestAnimationFrame(() => {
      if (ref.current === el && el.value === pasted.before) retype(el, pasted.from, pasted.to, pasted.text);
    });
  };

  /** Le blanc qui vient d’être tapé suit-il un raccourci ? Celui-ci devient son emoji. */
  const autoEmoji = (el: HTMLTextAreaElement) => {
    const caret = el.selectionStart;
    if (caret !== el.selectionEnd || caret < 1) return false;
    const found = emoticonBefore(el.value, caret - 1);
    if (!found) return false;
    retype(el, found.start, found.end, found.emoji, caret - found.text.length + found.emoji.length);
    converted.current = { at: found.start, emoji: found.emoji, text: found.text };
    return true;
  };

  /** Passe à la ligne dans une liste ou une citation (#2007), en une édition : une annulation la défait. */
  const continueList = (el: HTMLTextAreaElement) => {
    const caret = el.selectionStart;
    const next = caret === el.selectionEnd ? nextLine(el.value, caret) : null;
    if (!next) return false;
    // Un raccourci juste avant devient son emoji, comme devant un retour à la ligne tapé.
    const found = emoticons && next.start === caret ? emoticonBefore(el.value, caret) : null;
    retype(el, found?.start ?? next.start, next.end, (found?.emoji ?? "") + next.text);
    showCaret(el);
    if (live && !editing) noteTyping(live, el.value);
    return true;
  };

  /**
   * Le deux-points qui vient d’être tapé ferme-t-il un code connu (« :thumbsup: ») ? Il devient
   * son emoji, même quand le clavier du téléphone a corrigé le code juste avant (« :thumbs up: »,
   * #227) : Gboard envoie alors la correction et le deux-points ensemble.
   */
  const autoCode = (el: HTMLTextAreaElement, list: readonly Emoji[]) => {
    const caret = el.selectionStart;
    if (caret !== el.selectionEnd) return false;
    const typed = typedCode.current;
    const found = emojiCodeBefore(el.value, caret, list) ?? (typed && correctedCodeBefore(el.value, caret, typed, list));
    if (!found) return false;
    rememberEmoji(found.emoji.unicode);
    retype(el, found.start, caret, toned(found.emoji));
    return true;
  };

  /**
   * L’emoji de la barre de suggestions du clavier remplace le code en cours de frappe (#227) :
   * le deux-points d’ouverture, qui resterait seul devant lui, s’en va. Sur l’iPhone, le
   * clavier remplace le mot ; sous Android, Gboard l’efface d’un coup puis insère l’emoji,
   * ou, quand il compose le mot (souligné), l’emoji finit la composition (`compositionend`).
   */
  const keyboardEmoji = (el: HTMLTextAreaElement, inputType: string, data: string) => {
    const code = typedCode.current;
    const caret = el.selectionStart;
    if (!code || caret !== el.selectionEnd) return false;
    const replaced =
      inputType === "insertReplacementText" || inputType === "compositionend" || (inputType === "insertText" && code.erased);
    if (!replaced) return false;
    const found = keyboardEmojiForCode(el.value, caret, code, data);
    if (!found) return false;
    retype(el, found.start, caret, found.text);
    return true;
  };

  /**
   * Suit le code « :nom » en cours de frappe, après un changement qui ne l’a pas transformé.
   * Une correction du clavier l’efface (Gboard), le remplace (iPhone) ou le recompose (Gboard
   * qui compose le mot) : ces changements-là le gardent en mémoire, tel qu’il a été tapé.
   */
  const followCode = (el: HTMLTextAreaElement, inputType: string, before: string) => {
    const caret = el.selectionStart;
    const now = caret === el.selectionEnd ? emojiQuery(el.value, caret) : null;
    const code = typedCode.current;
    if (now) typedCode.current = { ...now, erased: false };
    else if (code && inputType.startsWith("delete")) {
      const erased = caret === code.start + 1 && before.length - el.value.length === code.query.length;
      typedCode.current = { ...code, erased };
    } else if (code && (inputType === "insertReplacementText" || inputType === "insertCompositionText")) {
      typedCode.current = { ...code, erased: false };
    } else typedCode.current = null;
  };

  // Retour arrière juste après une transformation : le raccourci revient, suivi de son blanc.
  // Par « beforeinput » : au clavier virtuel, la touche n’a souvent pas de nom.
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    const undo = (e: InputEvent) => {
      const last = converted.current;
      if (!last || e.inputType !== "deleteContentBackward") return;
      const after = last.at + last.emoji.length + 1;
      if (el.selectionStart !== after || el.selectionEnd !== after) return;
      if (el.value.slice(last.at, last.at + last.emoji.length) !== last.emoji) return;
      e.preventDefault();
      converted.current = null;
      kept.current = { at: last.at, text: last.text };
      retype(el, last.at, last.at + last.emoji.length, last.text, after - last.emoji.length + last.text.length);
    };
    el.addEventListener("beforeinput", undo);
    return () => el.removeEventListener("beforeinput", undo);
  });

  /** Entoure la sélection (gras, italique, barré, code) ; un second appel l'enlève. */
  const wrap = (marker: string) => {
    const { a, b } = selection();
    const n = marker.length;
    const around = value.slice(a - n, a) === marker && value.slice(b, b + n) === marker;
    // « *texte* » dans « **texte** » : c'est du gras, pas de l'italique à retirer.
    const longer = value[a - n - 1] === marker[0] || value[b + n] === marker[0];
    if (around && !longer) {
      replace(value.slice(0, a - n) + value.slice(a, b) + value.slice(b + n), a - n, b - n);
      return;
    }
    replace(value.slice(0, a) + marker + value.slice(a, b) + marker + value.slice(b), a + n, b + n);
  };

  const code = () => {
    const { a, b } = selection();
    if (!value.slice(a, b).includes("\n")) return wrap("`");
    const block = `\`\`\`\n${value.slice(a, b)}\n\`\`\``;
    replace(value.slice(0, a) + block + value.slice(b), a + 4, a + block.length - 4);
  };

  /** Lien : le texte choisi devient l'intitulé et l'adresse est à saisir (ou l'inverse). */
  const link = () => {
    const { a, b } = selection();
    const selected = value.slice(a, b);
    if (/^https?:\/\/\S+$/.test(selected)) {
      replace(`${value.slice(0, a)}[](${selected})${value.slice(b)}`, a + 1);
    } else if (selected) {
      const at = a + selected.length + 3;
      replace(`${value.slice(0, a)}[${selected}](url)${value.slice(b)}`, at, at + 3);
    } else {
      replace(`${value.slice(0, a)}[](url)${value.slice(b)}`, a + 1);
    }
  };

  /**
   * Préfixe les lignes choisies (titre, citation, listes) ; si elles l'ont
   * toutes déjà, il est retiré.
   */
  const prefixLines = (make: (index: number) => string, existing: RegExp) => {
    const { a, b } = selection();
    const start = value.lastIndexOf("\n", a - 1) + 1;
    const stop = value.indexOf("\n", b);
    const end = stop < 0 ? value.length : stop;
    const lines = value.slice(start, end).split("\n");
    const remove = lines.every((line) => existing.test(line));
    const block = lines.map((line, i) => (remove ? "" : make(i)) + line.replace(existing, "")).join("\n");
    replace(value.slice(0, start) + block + value.slice(end), a === b ? start + block.length : start, start + block.length);
  };

  const heading = () => prefixLines(() => "### ", /^#{1,6} /);
  const quote = () => prefixLines(() => "> ", /^> ?/);
  const bullets = () => prefixLines(() => "- ", /^[-*+] /);
  const numbers = () => prefixLines((i) => `${i + 1}. `, /^\d+[.)] /);

  const insert = (text: string) => {
    const { a, b } = selection();
    replace(value.slice(0, a) + text + value.slice(b), a + text.length);
  };

  /** Bouton « @ » : ouvre la liste, en début de mot. */
  const mention = () => {
    const { a } = selection();
    insert(a > 0 && !/\s/.test(value[a - 1]) ? " @" : "@");
  };

  /** Remplace ce qui se tape depuis `start` (le mot entier) par `label`, suivi d’une espace. */
  const complete = (el: HTMLTextAreaElement, start: number, label: string) => {
    const rest = value.slice(cursor);
    const word = /^[\p{L}\p{N}_.-]*/u.exec(rest)?.[0].length ?? 0;
    const space = rest.slice(word).startsWith(" ") ? "" : " ";
    // Le focus pendant le geste : iOS garde ainsi le clavier ouvert.
    el.focus({ preventScroll: true });
    retype(el, start, cursor + word, label + space, start + label.length + 1);
  };

  /** Le texte sans le nom en cours de frappe depuis `start`, qui va être remplacé. */
  const without = (start: number) => `${value.slice(0, start)} ${value.slice(cursor)}`;

  /**
   * La mention choisie remplace ce qui est tapé depuis « @ » (le mot entier), suivie d’une
   * espace. Comme un emoji choisi : par l’édition du navigateur, et le clavier reste ouvert.
   */
  const choose = (option: MentionOption) => {
    const el = ref.current;
    if (!token || !el) return;
    if (option.kind === "room") return complete(el, token.start, "@room");
    const people = options.filter((o) => o.kind === "person");
    const label = distinctPerson(option, without(token.start), mentionRefs, people);
    addMention(draftKey, { label, userId: option.userId }, !!editing);
    complete(el, token.start, label);
  };

  /** Le canal choisi, de même : « #nom », qui part en lien vers lui (#1812). */
  const chooseChannel = ({ channel, label }: ChannelOption) => {
    const el = ref.current;
    if (!channelToken || !el) return;
    const href = channelLink(channel);
    const inserted = distinctLabel(label, href, without(channelToken.start), mentionRefs);
    addMention(draftKey, { label: inserted, href }, !!editing);
    complete(el, channelToken.start, inserted);
  };

  /**
   * L’emoji choisi remplace le code tapé depuis « : », suivi d’une espace. Texte et curseur
   * tout de suite, comme pour un raccourci : la frappe continue aussitôt.
   */
  const chooseEmoji = (emoji: Emoji) => {
    const el = ref.current;
    if (!emojiToken || !el) return;
    const rest = value.slice(cursor);
    const code = /^[\p{L}\p{N}_+-]*:?/u.exec(rest)?.[0].length ?? 0;
    const space = rest.slice(code).startsWith(" ") ? "" : " ";
    // Le focus pendant le geste : iOS garde ainsi le clavier ouvert.
    el.focus({ preventScroll: true });
    rememberEmoji(emoji.unicode);
    // Dans la teinte choisie au sélecteur (#792).
    const glyph = toned(emoji);
    retype(el, emojiToken.start, cursor + code, glyph + space, emojiToken.start + glyph.length + 1);
  };

  /** La commande choisie remplace le premier mot, suivie d’une espace pour la suite. */
  const chooseCommand = (command: Command) => {
    const el = ref.current;
    if (!el) return;
    const text = commandText(command);
    const word = /^\S*/.exec(value)?.[0].length ?? 0;
    // Le focus pendant le geste : iOS garde ainsi le clavier ouvert.
    el.focus({ preventScroll: true });
    retype(el, 0, value[word] === " " ? word + 1 : word, text);
  };

  const cancel = () => {
    cancelEdit(draftKey);
    if (inPlace) backToComposer(draftKey);
  };

  const send = () => {
    if (editing ? !value.trim() : busy || !(value.trim() || ready)) return;
    // Un raccourci qui finit le message devient son emoji, sauf s’il a été rendu par Retour arrière.
    const keep = kept.current;
    converted.current = null;
    kept.current = null;
    typedCode.current = null;
    const found = emoticons ? emoticonBefore(value, value.length) : null;
    const text =
      found && !(keep && keep.at === found.start && keep.text === found.text)
        ? value.slice(0, found.start) + found.emoji
        : value;
    // « +:+1: » ou « +👍 » seul : une réaction au dernier message, comme dans Mattermost
    // (#740). La liste des codes se charge au besoin : « +: » n'ouvre pas les suggestions.
    const target = !editing && !ready && roomId && /^\+\S+$/.test(text.trim()) ? lastMessage(roomId, threadRoot) : null;
    if (target && roomId) {
      if (live) stopTyping(live);
      const reactWith = (key: string) => {
        toggleReaction(roomId, threadRoot, target, key, true);
        setDraft(draftKey, "");
      };
      const now = reactionShortcut(text, emojiList ?? null);
      if (now) return reactWith(now);
      if (!emojiList && /^\+:[^:\s]+:$/.test(text.trim())) {
        void loadEmoji().then(
          (list) => {
            const key = reactionShortcut(text, list);
            if (key) reactWith(key);
            else onSend?.(text);
          },
          () => onSend?.(text),
        );
        return;
      }
    }
    if (editing) {
      if (text !== value) setEditText(draftKey, text);
      void saveEdit(draftKey);
      // Encore ouverte : « @room » attend sa confirmation (#1827), qui prend le focus.
      if (inPlace && !getState().editing[draftKey]) backToComposer(draftKey);
    } else {
      if (live) stopTyping(live);
      onSend?.(text);
    }
  };

  const onKeyDown = (e: KeyboardEvent<HTMLTextAreaElement>) => {
    const plain = !e.shiftKey && !e.altKey && !e.metaKey && !e.ctrlKey;
    pastePlain.current = e.shiftKey && (e.metaKey || e.ctrlKey) && e.key.toLowerCase() === "v";
    if (suggesting) {
      if (e.key === "ArrowDown" || e.key === "ArrowUp") {
        e.preventDefault();
        setSelected((active + (e.key === "ArrowDown" ? 1 : count - 1)) % count);
        return;
      }
      if ((e.key === "Enter" || e.key === "Tab") && plain && !e.nativeEvent.isComposing) {
        e.preventDefault();
        if (open) choose(options[active]);
        else if (channelOpen) chooseChannel(channelOptions[active]);
        else if (emojiOpen) chooseEmoji(emojis[active]);
        else chooseCommand(commands[active]);
        return;
      }
      if (e.key === "Escape") {
        // Ferme la liste seulement : ni la modification ni le fil.
        e.preventDefault();
        e.stopPropagation();
        if (typing) setDismissed(typing.start);
        return;
      }
    }
    if (e.key === "Escape" && editing) {
      // Échap annule la modification, sans fermer le fil (raccourci global de App).
      e.preventDefault();
      e.stopPropagation();
      cancel();
      return;
    }
    if (e.key === "Escape" && replying) {
      // De même, Échap annule la réponse citée, le texte reste (#603).
      e.preventDefault();
      e.stopPropagation();
      cancelReply(draftKey);
      return;
    }
    // Maj+↑ dans la zone vide du canal : répondre dans le fil du dernier message (#740).
    const shiftOnly = e.shiftKey && !e.altKey && !e.metaKey && !e.ctrlKey;
    if (e.key === "ArrowUp" && shiftOnly && !value && !editing && !inPlace && roomId && !threadRoot) {
      if (replyToLast(roomId)) {
        e.preventDefault();
        focusPanelComposer();
      }
      return;
    }
    // Flèche du haut dans une zone vide : modifier son dernier message, comme dans Mattermost.
    if (e.key === "ArrowUp" && plain && !value && !editing && !inPlace && roomId) {
      if (editLast(roomId, threadRoot)) e.preventDefault();
      return;
    }
    const newLine = e.key === "Enter" && !e.nativeEvent.isComposing && !TOUCH && (shiftOnly || (plain && sendWithModifier));
    if (newLine && !suggesting && continueList(e.currentTarget)) {
      e.preventDefault();
      return;
    }
    if (e.key === "Enter" && !e.shiftKey && !e.nativeEvent.isComposing && !TOUCH) {
      // Les listes de suggestions ont déjà pris Entrée plus haut.
      const modifier = e.metaKey || e.ctrlKey;
      if (sendWithModifier && !modifier) return;
      e.preventDefault();
      send();
      return;
    }
    if (!(e.metaKey || e.ctrlKey)) return;
    // Raccourcis de Mattermost. La lettre tapée compte ; la touche physique
    // seulement quand ⌥ (Alt) change le caractère produit, comme ⌥⌘K sur Mac.
    const letter = /^[a-z]$/i.test(e.key) ? e.key.toLowerCase() : e.code.startsWith("Key") ? e.code.slice(3).toLowerCase() : "";
    const shortcut =
      !e.altKey && !e.shiftKey && letter === "b"
        ? () => wrap("**")
        : !e.altKey && !e.shiftKey && letter === "i"
          ? () => wrap("*")
          : !e.altKey && e.shiftKey && letter === "x"
            ? () => wrap("~~")
            : e.altKey && !e.shiftKey && letter === "k"
              ? link
              : null;
    if (shortcut) {
      e.preventDefault();
      shortcut();
    }
  };

  // Boutons de mise en forme : dans la barre au bureau ; au téléphone, dans une rangée à
  // part, que « Aa » ouvre (#369), pour que la barre tienne dans un écran de 320 px.
  const formatButtons = (
    <>
      <button
        type="button"
        className="icon-btn fmt bold"
        aria-label="Gras"
        title={`Gras (${keys("⌘B", "Ctrl+B")})`}
        onClick={() => wrap("**")}
      >
        B
      </button>
      <button
        type="button"
        className="icon-btn fmt italic"
        aria-label="Italique"
        title={`Italique (${keys("⌘I", "Ctrl+I")})`}
        onClick={() => wrap("*")}
      >
        I
      </button>
      <button
        type="button"
        className="icon-btn fmt strike"
        aria-label="Barré"
        title={`Barré (${keys("⇧⌘X", "Ctrl+Maj+X")})`}
        onClick={() => wrap("~~")}
      >
        S
      </button>
      {!inPlace && (
        <button type="button" className="icon-btn fmt wide-only" aria-label="Titre" title="Titre" onClick={heading}>
          H
        </button>
      )}
      <span className="bar-sep" aria-hidden="true" />
      <button
        type="button"
        className="icon-btn"
        aria-label="Lien"
        title={`Lien (${keys("⌥⌘K", "Ctrl+Alt+K")})`}
        onClick={link}
      >
        <IconLink />
      </button>
      <button type="button" className="icon-btn" aria-label="Code" title="Code" onClick={code}>
        <IconCode />
      </button>
      {!inPlace && (
        <button type="button" className="icon-btn wide-only" aria-label="Citation" title="Citation" onClick={quote}>
          <IconQuote />
        </button>
      )}
      <button type="button" className="icon-btn" aria-label="Liste à puces" title="Liste à puces" onClick={bullets}>
        <IconList />
      </button>
      {!inPlace && (
        <button type="button" className="icon-btn" aria-label="Liste numérotée" title="Liste numérotée" onClick={numbers}>
          <IconListOrdered />
        </button>
      )}
    </>
  );

  return (
    <div className="composer-wrap">
      <div className="composer" data-draft={inPlace ? undefined : draftKey}>
        {open && token && (
          <MentionList
            id={listId}
            options={options}
            selected={active}
            query={token.query}
            direct={direct}
            onHover={setSelected}
            onChoose={choose}
          />
        )}
        {channelOpen && channelToken && (
          <ChannelSuggestions
            id={channelListId}
            options={channelOptions}
            selected={active}
            query={channelToken.query}
            roomId={roomId}
            onHover={setSelected}
            onChoose={chooseChannel}
          />
        )}
        {emojiOpen && (
          <EmojiSuggestions id={emojiListId} options={emojis} selected={active} onHover={setSelected} onChoose={chooseEmoji} />
        )}
        {commandOpen && (
          <CommandSuggestions
            id={commandListId}
            options={commands}
            selected={active}
            onHover={setSelected}
            onChoose={chooseCommand}
          />
        )}
        {picking && (
          <EmojiPicker
            onPick={(unicode) => {
              setPicking(false);
              insert(unicode);
            }}
            onClose={(back) => {
              setPicking(false);
              // Au téléphone, le focus revient au bouton, comme après une fenêtre : la saisie
              // ouvrirait le clavier (#320).
              if (back) (IS_MOBILE ? emojiButton.current : ref.current)?.focus();
            }}
          />
        )}
        {canAttach && <ComposerFiles draftKey={draftKey} onRemoved={() => ref.current?.focus()} />}
        {recording && roomId && (
          <VoiceRecorder
            roomId={roomId}
            threadRoot={threadRoot}
            onDone={() => {
              setRecording(false);
              ref.current?.focus();
            }}
          />
        )}
        {!editing && <ComposerPreview draftKey={draftKey} onRemoved={() => ref.current?.focus()} />}
        {replying && !editing && (
          <div className="composer-context" id={`${id}-context`}>
            <IconQuoteReply size={16} />
            <strong>En réponse à {isolated(replying.senderName)}</strong>
            <span className="ellipsis">{replying.excerpt}</span>
            <button
              type="button"
              className="icon-btn"
              aria-label="Annuler la réponse"
              title="Annuler la réponse (Échap)"
              onMouseDown={(e) => e.preventDefault()}
              onClick={() => {
                cancelReply(draftKey);
                ref.current?.focus();
              }}
            >
              <IconClose size={16} />
            </button>
          </div>
        )}
        {editing && !inPlace && (
          <div className="composer-context" id={`${id}-context`}>
            <IconPen size={16} />
            <strong>Modifier le message</strong>
            <span className="ellipsis">{quotePreview(editing.original)}</span>
            <button
              type="button"
              className="icon-btn"
              aria-label="Annuler la modification"
              title="Annuler la modification"
              onMouseDown={(e) => e.preventDefault()}
              onClick={cancel}
            >
              <IconClose size={16} />
            </button>
          </div>
        )}
        {maybeSent && !editing && <MaybeSentNotice key={`${draftKey}-maybe`} />}
        {roomId && (
          <AbsentNotice key={draftKey} roomId={roomId} text={value} refs={mentionRefs} onInvited={() => ref.current?.focus()} />
        )}
        <label htmlFor={id} className="sr-only">
          {editing ? "Modifier le message" : label}
        </label>
        {/* L'étiquette est masquée et le texte indicatif s'efface à la saisie : le title
            reprend l'étiquette, au survol (RGAA 11.1.3). */}
        <MentionMirror input={ref} text={value} refs={mentionRefs} />
        <textarea
          id={id}
          ref={ref}
          // Réponse citée ou modification (#666) : le lecteur d’écran entend à quoi on répond, ou
          // ce qu’on modifie, en arrivant dans la zone de saisie.
          aria-describedby={(replying && !editing) || (editing && !inPlace) ? `${id}-context` : undefined}
          rows={2}
          value={value}
          title={editing ? "Modifier le message" : label}
          placeholder={editing ? undefined : placeholder}
          aria-autocomplete="list"
          aria-expanded={suggesting}
          aria-controls={suggesting ? shownList : undefined}
          aria-activedescendant={suggesting ? mentionOptionId(shownList, active) : undefined}
          onChange={(e) => {
            setValue(e.target.value);
            if (live && !editing) noteTyping(live, e.target.value);
            track(e.target);
            converted.current = null;
            if (retyping.current) return;
            const el = e.target;
            const typed = e.nativeEvent as InputEvent;
            if (typed.inputType === "historyUndo") undoRich(el, value);
            const text = typed.inputType === "insertText" ? (typed.data ?? "") : "";
            const blank = typed.inputType === "insertLineBreak" || typed.inputType === "insertParagraph" || /^\s$/u.test(text);
            const done =
              (emoticons && blank && autoEmoji(el)) ||
              (!!emojiList && text.endsWith(":") && autoCode(el, emojiList)) ||
              keyboardEmoji(el, typed.inputType ?? "", typed.data ?? "");
            if (!done) followCode(el, typed.inputType ?? "", value);
          }}
          onSelect={(e) => track(e.currentTarget)}
          onFocus={(e) => {
            setFocused(true);
            track(e.currentTarget);
          }}
          onBlur={() => {
            setFocused(false);
            converted.current = null;
            typedCode.current = null;
          }}
          onCompositionEnd={(e) => {
            keyboardEmoji(e.currentTarget, "compositionend", e.data);
          }}
          onKeyDown={onKeyDown}
          onPaste={(e) => {
            const data = e.clipboardData;
            const html = data.getData("text/html");
            const text = data.getData("text/plain").replace(/\r\n?/g, "\n");
            const bare = pastePlain.current;
            pastePlain.current = false;
            // Un tableur met aussi une image de ses cellules dans le presse-papiers : le texte suffit.
            const cells = !!text.trim() && /<table[\s>]/i.test(html);
            // Une image collée (⌘V) se joint au message.
            const pasted = cells ? [] : [...data.files];
            if (!pasted.length) {
              // ⌘⇧V, Ctrl Maj V : le texte brut, que le navigateur colle lui-même.
              if (!bare && (pasteLink(e.currentTarget, text) || (html && pasteRich(e.currentTarget, html, text)))) e.preventDefault();
              return;
            }
            if (!canAttach) return;
            e.preventDefault();
            void attachFiles(draftKey, pasted);
          }}
        />
        {canAttach && (
          <input
            ref={fileInput}
            type="file"
            multiple
            hidden
            tabIndex={-1}
            aria-hidden="true"
            onChange={(e) => {
              void attachFiles(draftKey, [...(e.target.files ?? [])]);
              e.target.value = "";
            }}
          />
        )}
        {/* Les boutons ne prennent pas le focus : la saisie le garde, et sur
            téléphone le clavier reste ouvert au lieu de se fermer sous le doigt. */}
        <div
          className="composer-bar"
          role="toolbar"
          aria-label={IS_MOBILE ? "Outils de saisie" : "Mise en forme"}
          onMouseDown={(e) => e.preventDefault()}
        >
          {IS_MOBILE ? (
            <button
              type="button"
              className={`icon-btn fmt-toggle${formatting ? " on" : ""}`}
              aria-label="Mise en forme"
              title="Mise en forme"
              aria-expanded={formatting}
              aria-controls={formatId}
              onClick={() => {
                formatOpen = !formatting;
                setFormatting(formatOpen);
              }}
            >
              <span aria-hidden="true">Aa</span>
            </button>
          ) : (
            formatButtons
          )}
          {!inPlace && (
            <>
              <span className="bar-sep" aria-hidden="true" />
              {canAttach && (
                <button
                  type="button"
                  className="icon-btn"
                  aria-label="Joindre un fichier"
                  title={limit !== null ? `Joindre un fichier (${formatMib(limit)} au plus)` : "Joindre un fichier"}
                  aria-haspopup={IS_ANDROID ? "dialog" : undefined}
                  onClick={() => {
                    const input = fileInput.current;
                    if (!input) return;
                    // Android n’a pas le menu d’iOS : la feuille du téléphone le remplace (#336).
                    if (IS_ANDROID) openSheet({ kind: "attach", pick: (source) => pickFiles(input, source) });
                    else input.click();
                  }}
                >
                  <IconClip />
                </button>
              )}
              {/* Message vocal (#964) : au bureau, quand la fenêtre sait enregistrer. */}
              {canAttach && canRecordVoice() && (
                <button
                  type="button"
                  className="icon-btn"
                  aria-label="Enregistrer un message vocal"
                  title="Enregistrer un message vocal"
                  disabled={recording}
                  onClick={() => setRecording(true)}
                >
                  <IconMic />
                </button>
              )}
              {/* Sondage (#637), au téléphone aussi (#701) : dans le canal, pas dans un fil. */}
              {canAttach && !threadRoot && (
                <button
                  type="button"
                  className="icon-btn"
                  aria-label="Créer un sondage"
                  title="Créer un sondage"
                  aria-haspopup="dialog"
                  onClick={() => roomId && openModal("poll-create", roomId)}
                >
                  <IconPoll />
                </button>
              )}
              <button
                type="button"
                ref={emojiButton}
                className="icon-btn emoji-toggle"
                aria-label="Insérer un emoji"
                title="Insérer un emoji"
                aria-haspopup="dialog"
                aria-expanded={picking}
                onClick={() => {
                  // Refermé par son bouton : au bureau, le focus revient à la saisie.
                  if (picking && !IS_MOBILE) ref.current?.focus();
                  setPicking(!picking);
                }}
              >
                <IconSmile />
              </button>
              <button
                type="button"
                className="icon-btn"
                aria-label="Mentionner quelqu’un"
                title="Mentionner quelqu’un"
                onClick={mention}
              >
                <IconAt />
              </button>
            </>
          )}
          {inPlace ? (
            <>
              <span className="hint">Échap pour annuler · Entrée pour enregistrer</span>
              {/* Ensemble, pour passer à la ligne d'un bloc quand la place manque. */}
              <span className="msg-edit-actions">
                <button type="button" className="btn btn-secondary btn-sm" onClick={cancel}>
                  Annuler
                </button>
                <button type="button" className="btn btn-primary btn-sm" onClick={send} disabled={!value.trim()}>
                  Enregistrer
                </button>
              </span>
            </>
          ) : (
            <>
              <span className="hint send-hint">
                {sendWithModifier ? `${keys("⌘", "Ctrl")} + Entrée : envoyer` : "Maj + Entrée : nouvelle ligne"}
              </span>
              {/* Au bureau seulement (#1776) : un téléphone endort l’app, l’heure serait toujours manquée. */}
              {!IS_MOBILE && !editing && roomId && later && (
                <button
                  type="button"
                  className="icon-btn"
                  aria-label="Envoyer plus tard"
                  title="Envoyer plus tard"
                  onClick={() => askSendLater(roomId, threadRoot)}
                >
                  <IconClock />
                </button>
              )}
              <button
                type="button"
                className="btn btn-primary btn-sm btn-icon"
                aria-label={editing ? "Enregistrer" : "Envoyer"}
                title={editing ? "Enregistrer" : "Envoyer"}
                onClick={send}
                disabled={editing ? !value.trim() : busy || (!value.trim() && !ready)}
              >
                {editing ? <IconCheck size={16} /> : <IconSend size={16} />}
              </button>
            </>
          )}
        </div>
        {/* Téléphone (#369) : la mise en forme, sous la barre, juste au-dessus du clavier. Elle
            suit « Aa » dans l'ordre de lecture, et ne prend pas le focus non plus. */}
        {IS_MOBILE && (
          <div
            id={formatId}
            className="composer-bar composer-format"
            role="toolbar"
            aria-label="Mise en forme"
            hidden={!formatting}
            onMouseDown={(e) => e.preventDefault()}
          >
            {formatButtons}
          </div>
        )}
      </div>
      {/* L’envoi en cours prend la place de qui écrit. Le lecteur d’écran l’a déjà eu, par `announce`. */}
      {sending > 0 ? (
        <div className="typing-line">{sendingText(sending)}</div>
      ) : (
        writers && writers.length > 0 && <TypingLine names={writers} />
      )}
    </div>
  );
}

const MAYBE_SENT = "Ce message est peut-être déjà parti. Vérifiez dans la conversation avant de l’envoyer.";

/** Message programmé repris alors que son envoi est incertain (#1962) : « Modifier » ne fait pas oublier le doublon. */
function MaybeSentNotice() {
  useEffect(() => announce(MAYBE_SENT), []);
  return (
    <div className="composer-context composer-absent">
      <IconAlert size={16} />
      <span className="grow">{MAYBE_SENT}</span>
    </div>
  );
}

/**
 * Qui écrit (#605), comme dans Mattermost : sous la zone de saisie, sans la déplacer. Pas une
 * région annoncée : un lecteur d’écran la lirait à chaque frappe des autres.
 */
function TypingLine({ names }: { names: string[] }) {
  const who: ReactNode =
    names.length > 3 ? (
      "Plusieurs personnes écrivent…"
    ) : (
      <>
        {names.map((name, i) => (
          <span key={i}>
            {i > 0 && (i === names.length - 1 ? " et " : ", ")}
            <strong>{isolated(name)}</strong>
          </span>
        ))}
        {names.length === 1 ? " écrit…" : " écrivent…"}
      </>
    );
  return <div className="typing-line">{who}</div>;
}
