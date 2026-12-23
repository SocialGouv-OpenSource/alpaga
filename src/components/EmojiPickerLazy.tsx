// Le sélecteur d’emoji, chargé à sa première ouverture (#264). Sans `lazy` ni `Suspense` : après
// un contenu d’attente, même vide, React retient l’affichage 300 ms, y compris quand le module
// est déjà là (#1106).

import { useEffect, useState, type ComponentProps } from "react";
import type { EmojiPicker as Picker } from "./EmojiPicker";

let loaded: typeof Picker | null = null;

export function EmojiPicker(props: ComponentProps<typeof Picker>) {
  const [Loaded, setLoaded] = useState(() => loaded);
  useEffect(() => {
    if (Loaded) return;
    let live = true;
    import("./EmojiPicker").then(
      (module) => {
        loaded = module.EmojiPicker;
        if (live) setLoaded(() => module.EmojiPicker);
      },
      // Comme avec `lazy` : l’échec remonte à la limite d’erreur.
      (error: unknown) =>
        live &&
        setLoaded(() => {
          throw error;
        }),
    );
    return () => {
      live = false;
    };
  }, [Loaded]);
  return Loaded && <Loaded {...props} />;
}
