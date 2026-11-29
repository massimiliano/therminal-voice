//! Dal microfono ai 16 kHz che i modelli si aspettano, senza ripiegamento.
//!
//! La versione precedente interpolava linearmente fra due campioni vicini. Con
//! un microfono a 48 kHz, che e quello dei Mac, il rapporto e tre esatto:
//! l'interpolazione cadeva sempre su un campione vero, e il risultato era
//! prendere un campione ogni tre e buttare gli altri due. Nessun filtro.
//!
//! Buttare campioni senza filtrare prima ha un nome, aliasing, e un effetto
//! preciso: tutto quello che il microfono ha sentito fra gli 8 e i 24 kHz non
//! sparisce, si ripiega dentro la banda da 0 a 8 kHz e si somma alla voce. Li
//! sopra stanno le "s", le "f", il fruscio dell'ambiente e la ventola: un tono a
//! 10 kHz usciva come un tono a 6 kHz, a volume pieno, in mezzo al parlato.
//!
//! Qui ogni campione d'uscita e una media pesata dei campioni attorno, con pesi
//! scelti per lasciar passare tutto fino a circa 6,7 kHz e togliere quello che
//! sta oltre gli 8,5 (un seno cardinale finestrato). Lo stesso tono a 10 kHz
//! esce attenuato di oltre sessanta decibel.
//!
//! I pesi dipendono solo da dove cade il campione d'uscita fra due campioni
//! d'ingresso, e quelle posizioni si ripetono: una sola a 48 kHz, 160 a 44,1.
//! Si calcolano una volta per frequenza e poi sono solo moltiplicazioni, due o
//! tre millisecondi di calcolo per ogni secondo di audio.

pub const TARGET_RATE: u32 = 16_000;

/// Dove taglia il filtro, come quota della frequenza piu bassa fra ingresso e
/// uscita. Sotto la meta, che e il limite teorico, per lasciare al filtro lo
/// spazio di scendere prima che cominci il ripiegamento.
const CUTOFF: f64 = 0.475;

/// Quanti zeri del seno cardinale per lato. Piu sono, piu il filtro e ripido e
/// piu costa: con 24 la banda di transizione e larga circa 1,7 kHz.
const ZERO_CROSSINGS: f64 = 24.0;

pub struct Resampler {
    source_rate: u32,
    channels: usize,
    /// Campioni d'ingresso considerati per lato attorno al centro.
    reach: isize,
    /// Un gruppo di pesi per ogni posizione possibile del centro fra due
    /// campioni d'ingresso. Vuoto quando non c'e niente da fare.
    phases: Vec<Vec<f32>>,
    /// Passo fra una posizione e la successiva, in sedicimillesimi di campione.
    phase_step: u64,
}

fn gcd(a: u64, b: u64) -> u64 {
    if b == 0 {
        a
    } else {
        gcd(b, a % b)
    }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-12 {
        1.0
    } else {
        let px = std::f64::consts::PI * x;
        px.sin() / px
    }
}

/// Finestra di Blackman, da -1 a 1. Porta i pesi a zero ai bordi senza lo
/// scalino che lascerebbe ondulazioni in banda.
fn blackman(u: f64) -> f64 {
    if u.abs() >= 1.0 {
        return 0.0;
    }

    let pu = std::f64::consts::PI * u;
    0.42 + 0.5 * pu.cos() + 0.08 * (2.0 * pu).cos()
}

impl Resampler {
    pub fn new(source_rate: u32, channels: u16) -> Self {
        let channels = channels.max(1) as usize;

        if source_rate == TARGET_RATE || source_rate == 0 {
            return Self {
                source_rate: TARGET_RATE,
                channels,
                reach: 0,
                phases: Vec::new(),
                phase_step: TARGET_RATE as u64,
            };
        }

        let lowest = source_rate.min(TARGET_RATE) as f64;
        // In cicli per campione d'ingresso.
        let cutoff = CUTOFF * lowest / source_rate as f64;
        let half_width = ZERO_CROSSINGS / (2.0 * cutoff);
        let reach = half_width.ceil() as isize;

        let step = gcd(source_rate as u64, TARGET_RATE as u64);
        let count = (TARGET_RATE as u64 / step) as usize;

        let phases = (0..count)
            .map(|phase| {
                let fraction = (phase as u64 * step) as f64 / TARGET_RATE as f64;

                let mut weights: Vec<f64> = (-reach..=reach + 1)
                    .map(|offset| {
                        let distance = offset as f64 - fraction;
                        blackman(distance / half_width) * sinc(2.0 * cutoff * distance)
                    })
                    .collect();

                // Somma uno: un segnale costante deve uscire uguale a come entra.
                let sum: f64 = weights.iter().sum();
                for weight in &mut weights {
                    *weight /= sum;
                }

                weights.into_iter().map(|weight| weight as f32).collect()
            })
            .collect();

        Self {
            source_rate,
            channels,
            reach,
            phases,
            phase_step: step,
        }
    }

    fn frames(&self, raw: &[f32]) -> usize {
        raw.len() / self.channels
    }

    /// Quanti campioni a 16 kHz corrispondono a tutto l'ingresso.
    pub fn output_len(&self, raw: &[f32]) -> usize {
        let frames = self.frames(raw) as u64;
        ((frames * TARGET_RATE as u64 + self.source_rate as u64 / 2) / self.source_rate as u64)
            as usize
    }

    /// Un campione d'ingresso in mono: la media dei canali conserva la voce
    /// meglio dello scarto di tutti tranne il primo.
    fn mono(&self, raw: &[f32], frame: usize) -> f32 {
        if self.channels == 1 {
            return raw[frame];
        }

        let start = frame * self.channels;
        raw[start..start + self.channels].iter().sum::<f32>() / self.channels as f32
    }

    /// Dove cade il campione d'uscita `index`: il campione d'ingresso subito
    /// prima, e quale gruppo di pesi usare.
    fn locate(&self, index: usize) -> (isize, usize) {
        let position = index as u64 * self.source_rate as u64;
        let base = (position / TARGET_RATE as u64) as isize;
        let phase = ((position % TARGET_RATE as u64) / self.phase_step) as usize;

        (base, phase)
    }

    /// Il campione d'uscita `index`. Quello che manca prima dell'inizio o dopo
    /// la fine dell'ingresso conta come silenzio.
    fn sample(&self, raw: &[f32], frames: usize, index: usize) -> f32 {
        if self.phases.is_empty() {
            return if index < frames { self.mono(raw, index) } else { 0.0 };
        }

        let (base, phase) = self.locate(index);
        let weights = &self.phases[phase];
        let first = base - self.reach;

        let mut sum = 0.0f32;
        for (offset, weight) in weights.iter().enumerate() {
            let frame = first + offset as isize;

            if frame >= 0 && (frame as usize) < frames {
                sum += self.mono(raw, frame as usize) * weight;
            }
        }

        sum
    }

    /// Porta a 16 kHz tutto quello che si puo gia calcolare per intero.
    ///
    /// Un campione d'uscita ha bisogno anche dei campioni d'ingresso che lo
    /// seguono: finche non sono arrivati lo si lascia al giro dopo, invece di
    /// calcolarlo con del silenzio al loro posto. E quello che rende il
    /// risultato identico comunque arrivi l'ingresso, a pezzi mentre si
    /// registra o tutto insieme alla fine: la dettatura in tempo reale spedisce
    /// i campioni man mano, e la coda deve attaccarsi senza un salto.
    pub fn advance(&self, raw: &[f32], out: &mut Vec<f32>) {
        let frames = self.frames(raw);

        loop {
            let index = out.len();

            let ready = if self.phases.is_empty() {
                index < frames
            } else {
                let (base, _) = self.locate(index);
                base + self.reach + 1 < frames as isize
            };

            if !ready {
                return;
            }

            out.push(self.sample(raw, frames, index));
        }
    }

    /// Chiude la registrazione: calcola anche gli ultimi campioni, per i quali
    /// l'ingresso che li segue non arrivera piu.
    pub fn finish(&self, raw: &[f32], out: &mut Vec<f32>) {
        self.advance(raw, out);

        let frames = self.frames(raw);
        let total = self.output_len(raw);

        while out.len() < total {
            let index = out.len();
            out.push(self.sample(raw, frames, index));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(rate: u32, hz: f64, seconds: f64, channels: usize) -> Vec<f32> {
        let frames = (rate as f64 * seconds) as usize;
        let mut raw = Vec::with_capacity(frames * channels);

        for frame in 0..frames {
            let value = (2.0 * std::f64::consts::PI * hz * frame as f64 / rate as f64).sin() * 0.5;
            for _ in 0..channels {
                raw.push(value as f32);
            }
        }

        raw
    }

    fn resample(rate: u32, channels: u16, raw: &[f32]) -> Vec<f32> {
        let resampler = Resampler::new(rate, channels);
        let mut out = Vec::new();
        resampler.finish(raw, &mut out);
        out
    }

    /// Quanto e rimasto del tono, in decibel rispetto a com'era entrato. I
    /// bordi restano fuori: li il filtro vede silenzio da un lato.
    fn level_db(out: &[f32]) -> f64 {
        let body = &out[400..out.len() - 400];
        let rms = (body.iter().map(|s| (*s as f64).powi(2)).sum::<f64>() / body.len() as f64).sqrt();

        20.0 * (rms / (0.5 / 2f64.sqrt())).log10()
    }

    /// La voce sta qui sotto, e deve uscire com'e entrata.
    #[test]
    fn quello_che_sta_in_banda_passa_intatto() {
        for rate in [48_000, 44_100, 96_000, 22_050] {
            for hz in [200.0, 1_000.0, 3_000.0, 6_000.0] {
                let db = level_db(&resample(rate, 1, &tone(rate, hz, 1.0, 1)));
                assert!(db.abs() < 0.3, "{hz} Hz da {rate} Hz: {db:.2} dB");
            }
        }
    }

    /// Il difetto che questo modulo toglie. A 48 kHz la versione precedente
    /// prendeva un campione ogni tre: un tono a 10 kHz usciva come un tono a
    /// 6 kHz a volume pieno, cioe a 0 dB su questa stessa misura.
    #[test]
    fn quello_che_sta_sopra_non_si_ripiega_sulla_voce() {
        for rate in [48_000, 44_100, 96_000] {
            for hz in [9_000.0, 10_000.0, 14_000.0, 20_000.0] {
                let db = level_db(&resample(rate, 1, &tone(rate, hz, 1.0, 1)));
                assert!(db < -55.0, "{hz} Hz da {rate} Hz: {db:.1} dB");
            }
        }
    }

    /// Un microfono Bluetooth in chiamata consegna 8 kHz: qui si sale invece di
    /// scendere, e la voce deve restare dov'e.
    #[test]
    fn salire_da_una_frequenza_piu_bassa_conserva_la_voce() {
        let db = level_db(&resample(8_000, 1, &tone(8_000, 1_000.0, 1.0, 1)));
        assert!(db.abs() < 0.3, "{db:.2} dB");
    }

    #[test]
    fn a_sedici_chilohertz_non_si_tocca_niente() {
        let raw = tone(16_000, 1_000.0, 0.5, 1);
        assert_eq!(resample(16_000, 1, &raw), raw);
    }

    #[test]
    fn lo_stereo_diventa_la_media_dei_due_canali() {
        let mono = resample(48_000, 1, &tone(48_000, 1_000.0, 0.5, 1));
        let stereo = resample(48_000, 2, &tone(48_000, 1_000.0, 0.5, 2));

        assert_eq!(mono.len(), stereo.len());
        for (a, b) in mono.iter().zip(&stereo) {
            assert!((a - b).abs() < 1e-6);
        }
    }

    #[test]
    fn la_durata_non_cambia() {
        for (rate, frames) in [(48_000u32, 48_000usize), (44_100, 44_100), (44_100, 12_345), (8_000, 4_000)] {
            let out = resample(rate, 1, &vec![0.0; frames]);
            let expected = (frames as f64 * 16_000.0 / rate as f64).round() as usize;
            assert_eq!(out.len(), expected, "{frames} campioni a {rate} Hz");
        }
    }

    /// La garanzia su cui si regge la dettatura in tempo reale: leggere a pezzi
    /// mentre la registrazione cresce da gli stessi campioni, uno per uno, che
    /// ricampionare tutto alla fine. Con pezzi di misura irregolare, come
    /// quelli che consegna il microfono.
    #[test]
    fn a_pezzi_o_tutto_insieme_il_risultato_e_identico() {
        for (rate, channels) in [(48_000u32, 1u16), (44_100, 1), (44_100, 2), (96_000, 2), (16_000, 1), (8_000, 1)] {
            let per_frame = channels as usize;
            let raw: Vec<f32> = (0..(rate as usize * 2 + 137) * per_frame)
                .map(|i| ((i as f32 * 0.013).sin() * 0.6) + ((i % 7) as f32 * 0.01))
                .collect();

            let intero = resample(rate, channels, &raw);

            let resampler = Resampler::new(rate, channels);
            let mut a_pezzi = Vec::new();
            let mut arrivati = 0usize;
            let mut massimo_in_attesa = 0usize;

            while arrivati < raw.len() {
                arrivati = (arrivati + 941 * per_frame).min(raw.len());
                resampler.advance(&raw[..arrivati], &mut a_pezzi);

                // Quello gia consegnato e un prefisso esatto del risultato
                // finale: e cio che lo streaming ha spedito.
                assert_eq!(a_pezzi[..], intero[..a_pezzi.len()], "{rate} Hz, {channels} canali");
                massimo_in_attesa = massimo_in_attesa.max(
                    resampler.output_len(&raw[..arrivati]) - a_pezzi.len(),
                );
            }

            resampler.finish(&raw, &mut a_pezzi);
            assert_eq!(a_pezzi, intero, "{rate} Hz, {channels} canali");

            // Il ritardo dello streaming rispetto al microfono resta di pochi
            // millisecondi: a 16 kHz, 64 campioni sono quattro.
            assert!(massimo_in_attesa <= 64, "{rate} Hz: {massimo_in_attesa} campioni in attesa");
        }
    }
}
