// REQ-033 — le son des annonces : deux notes qui montent, créées par la page (Web Audio).

// Pour chaque note : sa fréquence, son début et sa fin, en secondes.
const NOTES = [
  [659.25, 0, 0.18],
  [880, 0.12, 0.4],
];
const VOLUME = 0.2;
const MONTEE = 0.01;
const SILENCE = 0.001;
// Un contexte qui ne démarre pas dans ce délai est bloqué.
const ATTENTE = 1000;

function programmer(contexte) {
  const origine = contexte.currentTime;
  let derniere;
  for (const [frequence, debut, fin] of NOTES) {
    const note = contexte.createOscillator();
    const volume = contexte.createGain();
    note.type = 'sine';
    note.frequency.value = frequence;
    volume.gain.setValueAtTime(0, origine + debut);
    volume.gain.linearRampToValueAtTime(VOLUME, origine + debut + MONTEE);
    volume.gain.exponentialRampToValueAtTime(SILENCE, origine + fin);
    note.connect(volume).connect(contexte.destination);
    note.start(origine + debut);
    note.stop(origine + fin);
    derniere = note;
  }
  derniere.onended = () => contexte.close();
}

// Bloqué par le navigateur ou sans Web Audio : rien, et rien n'est joué plus tard.
export async function jouer() {
  try {
    // Neuf à chaque son : rien de ce qui était en attente ne sort plus tard.
    const contexte = new AudioContext();
    const limite = setTimeout(() => contexte.close(), ATTENTE);
    await contexte.resume();
    clearTimeout(limite);
    if (contexte.state === 'running') programmer(contexte);
  } catch {
    // La notification et les avis de la page disent le reste.
  }
}
