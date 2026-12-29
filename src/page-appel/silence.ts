// Les bibliothèques écrivent des identifiants de compte et de salon dans la console, même quand on
// leur demande de se taire. À importer en premier : elles gardent la fonction qu'elles y trouvent.

const mute = () => undefined;
for (const name of ["debug", "info", "log", "trace", "warn", "error"] as const) console[name] = mute;

export {};
