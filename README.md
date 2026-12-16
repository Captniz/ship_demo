# Demo IA delle navi

Questo progetto mostra alberi comportamentali per NPC navali su una mappa
esagonale generata. Per avviare la demo interattiva Bevy, dalla directory
principale del repository esegui:

```bash
cargo run --bin demo-play
```

Premi **Spazio** per avanzare di un turno, **1–9** per attivare gli eventi della
demo corrente, **D** per passare da Camper, Stalker, Traitor e Scammer, e **Q**
oppure **Escape** per uscire. **F1** attiva o disattiva la telecamera libera.
La console mostra lo stato corrente, il comportamento valutato e l'ultima
azione. Le istruzioni iniziali e gli aggiornamenti di ogni turno o evento
vengono stampati anche nel terminale da cui è stato avviato `cargo run`, con
un formato riquadrato e testo adattato alla larghezza.

## Comportamenti delle navi

Tutte le navi condividono una serie di comportamenti di base, oltre alla
strategia specifica: raccolta di indizi sulle isole, analisi e deduzione degli
indizi, ricerca dei percorsi, guarigione e gestione dello stato. Queste demo si
concentrano sulle strategie distintive delle navi e non simulano tutti i
comportamenti di base condivisi; ad esempio, qui non sono attualmente simulati
la raccolta degli indizi e il recupero dello scafo.

### Camper

Il Camper sceglie un'isola e naviga verso una casella d'acqua libera e
disoccupata adiacente. Se il percorso è bloccato, il punto di ormeggio
dell'isola è occupato oppure, durante la navigazione, incontra una nave ostile
nel raggio di bombardamento, sceglie un'altra isola (e fugge se minacciato).
Una volta raggiunta la destinazione, vi si ferma per un massimo di 10 turni.
Bombarda le navi visibili a portata; dopo aver sparato, si sposta in un'altra
casella costiera libera prima di sparare di nuovo. Cambia isola quando termina
il periodo di sosta o il punto di ormeggio viene occupato.

**Evento 1** fa apparire una nave nel campo visivo e nel raggio di
bombardamento del Camper.

### Stalker

Lo Stalker pattuglia le isole finché non avvista una nave, poi la segue
mantenendo una distanza pari a `raggio di bombardamento + 2`. Inizia a
bombardare quando il bersaglio ha visitato almeno tre isole, l'inseguimento è
durato 30 turni oppure il bersaglio ha meno integrità dello Stalker. Se, al
verificarsi di una di queste condizioni, il bersaglio è fuori dal raggio di
bombardamento, lo Stalker prima si avvicina. Dopo aver affondato il bersaglio,
riprende a pattugliare le isole.

**Evento 1** fa apparire una nave che visita le isole, **2** una nave che si
sposta casualmente e **3** una nave più debole.

### Traitor

Il Traitor pattuglia le isole finché non avvista una nave, a cui propone
un'alleanza. Se la proposta viene accettata, si avvicina alla nave e la
bombarda fino ad affondarla. Se viene rifiutata, se ne ricorda, riprende a
vagare e fugge se si avvicina al raggio di bombardamento di chi l'ha rifiutata.
Non propone di nuovo un'alleanza a una nave che l'ha già rifiutata.

**Evento 1** fa apparire una nave ferma che rifiuta l'alleanza; **2** fa
apparire una nave errante che l'accetta.

### Scammer

Lo Scammer naviga da un'isola all'altra e vi si ormeggia. A ogni turno invia
tre lettere insieme alla sua normale azione, una a ciascuna delle tre navi
nemiche. L'ordine dei destinatari ruota e ogni lettera contiene quattro indizi
identici che indicano una falsa destinazione costiera casuale, chiamata
**Rick Cell**. In base alle regole di generazione della mappa, quella casella
costiera non può contenere il vero tesoro. La demo registra destinatario,
contenuto degli indizi e testo di ogni lettera, ma non applica né valuta gli
indizi. Ogni cinque turni, se non ha già un'alleanza e vede una nave nemica,
propone un'alleanza alla nave visibile più vicina alla sua stima della posizione
del tesoro. In questa demo, che non usa indizi per calcolare la stima, essa
corrisponde alla casella d'acqua libera più vicina al centro della mappa.
**Evento 1** programma la rottura dell'alleanza corrente per il turno
successivo. Nella demo, le navi a cui viene proposta un'alleanza la accettano,
così è possibile provare l'interazione per interromperla.

Il testo della lettera fa riferimento a una canzone di Rick Astley e dice al
destinatario che è stato vittima di un Rickroll; il testo della canzone non è
riportato.

#### Fase 2 — Raccolta (pianificata)

Lo Scammer conserverà come voci gli indizi ricevuti dalle altre navi, ma si
fiderà soltanto di quelli ottenuti sulle isole. Confronterà le voci con gli
indizi attendibili: se un indizio ricevuto contraddice quelli attendibili
ottenuti sulle isole, il mittente verrà identificato come bugiardo e le sue
informazioni saranno ignorate. La Fase 2 è descritta qui, ma non è implementata
nella demo.

## Isole, vento e limiti della demo

Nel gioco le isole curano le navi. In queste demo comportamentali le isole sono
usate come destinazioni di pattuglia o di sosta; il recupero dell'integrità
dello scafo non è attualmente simulato nelle demo di Camper, Stalker, Traitor
e Scammer.

Le navi si muovono soltanto sulle caselle d'acqua libera e non possono navigare
nella direzione del vento. Quando il vento impedisce una rotta diretta, la
console segnala che la nave sta seguendo un percorso alternativo.
