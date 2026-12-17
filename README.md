# Demo IA delle navi

Questo progetto mostra alberi comportamentali per NPC navali su una mappa
esagonale generata. Per avviare la demo interattiva Bevy, dalla directory
principale del repository esegui:

```bash
cargo run --bin demo-play
```

Premi **Spazio** per avanzare di un turno, **1–9** per attivare gli eventi della
demo corrente, **D** per passare da Camper, Stalker, Traitor, Scammer e Ace, e
**Q** oppure **Escape** per uscire. **F1** attiva o disattiva la telecamera libera.
La console mostra lo stato corrente, il comportamento valutato e l'ultima
azione. Le istruzioni iniziali e gli aggiornamenti di ogni turno o evento
vengono stampati anche nel terminale da cui è stato avviato `cargo run`, con
un formato riquadrato e testo adattato alla larghezza.

## Comportamenti delle navi

Tutte le navi condividono una serie di comportamenti di base, oltre alla
strategia specifica: raccolta di indizi sulle isole, analisi e deduzione degli
indizi (compresa la capacità di distinguere quelli veri da quelli falsi),
ricerca dei percorsi, guarigione e gestione dello stato. Queste demo si
concentrano sulle strategie distintive delle navi e non simulano tutti i
comportamenti di base condivisi: Ace registra la visita alle isole come
raccolta di indizi, ma il contenuto e l'analisi degli indizi non sono simulati.
Il recupero dello scafo è dimostrato dallo stato Survivor di Ace.

### Camper

Il Camper sceglie un'isola e naviga verso una casella d'acqua libera e
disoccupata adiacente. Se il percorso è bloccato, il punto di ormeggio
dell'isola è occupato oppure, durante la navigazione, incontra una nave ostile
nel raggio di bombardamento, sceglie un'altra isola (e fugge se minacciato).
Una volta raggiunta la destinazione, vi si ferma per un massimo di 10 turni.
Bombarda le navi visibili a portata; dopo aver sparato, si sposta in un'altra
casella costiera libera prima di sparare di nuovo. Cambia isola quando termina
il periodo di sosta o il punto di ormeggio viene occupato.

```text
IF has_target:
  IF target_is_available:
    IF is_at_target:
      IF camp_needs_starting: START_CAMPING
      ELSE IF camp_has_expired: CHANGE_ISLAND
      ELSE IF retreat_is_pending: MOVE_ALONG_COAST
      ELSE IF ship_is_in_view: SHOOT
      ELSE: HOLD
    ELSE:
      IF target_is_occupied: CHANGE_ISLAND
      ELSE IF route_exists:
        IF hostile_is_in_bombard_range: FLEE
        ELSE: GO_TO_ISLAND
      ELSE: CHANGE_ISLAND
  ELSE: CHANGE_ISLAND
ELSE: CHOOSE_ISLAND
```

**Evento 1** fa apparire una nave nel campo visivo e nel raggio di
bombardamento del Camper.

### Stalker

Lo Stalker pattuglia le isole finché non avvista una nave, poi la segue
mantenendo una distanza pari a `raggio di bombardamento + 2`. Inizia a
bombardare quando il bersaglio ha visitato almeno tre isole, l'inseguimento è
durato 20 turni oppure il bersaglio ha meno integrità dello Stalker. Se, al
verificarsi di una di queste condizioni, il bersaglio è fuori dal raggio di
bombardamento, lo Stalker prima si avvicina. Dopo aver affondato il bersaglio,
riprende a pattugliare le isole.

```text
IF has_target:
  IF target_is_alive:
    IF target_visited_three_islands:
      IF target_is_in_bombard_range: BOMBARD_ISLANDS
      ELSE: APPROACH_ISLANDS
    ELSE IF target_roamed_too_long:
      IF target_is_in_bombard_range: BOMBARD_ROAM
      ELSE: APPROACH_ROAM
    ELSE IF target_has_less_health:
      IF target_is_in_bombard_range: BOMBARD_HEALTH
      ELSE: APPROACH_HEALTH
    ELSE: FOLLOW_TARGET
  ELSE: FORGET_TARGET
ELSE:
  IF ship_is_in_view: ACQUIRE_TARGET
  ELSE IF has_island_target:
    IF is_at_island: CHOOSE_ISLAND
    ELSE: MOVE_BETWEEN_ISLANDS
  ELSE: CHOOSE_ISLAND
```

**Evento 1** fa apparire una nave che visita le isole, **2** una nave che si
sposta casualmente e **3** una nave più debole.

### Traitor

Il Traitor pattuglia le isole finché non avvista una nave, a cui propone
un'alleanza. Se la proposta viene accettata, si avvicina alla nave e la
bombarda fino ad affondarla. Se viene rifiutata, se ne ricorda, riprende a
vagare e fugge se si avvicina al raggio di bombardamento di chi l'ha rifiutata.
Non propone di nuovo un'alleanza a una nave che l'ha già rifiutata.

```text
IF has_target:
  IF target_is_alive:
    IF alliance_is_accepted:
      IF target_is_in_bombard_range: BOMBARD_ACCEPTED_SHIP
      ELSE: APPROACH_ACCEPTED_SHIP
    ELSE IF alliance_is_refused: RESUME_ROAMING
    ELSE IF alliance_is_pending: WAIT_FOR_ALLIANCE_RESPONSE
    ELSE: REQUEST_ALLIANCE
  ELSE: FORGET_TARGET
ELSE:
  IF refused_ship_is_in_bombard_range: FLEE_REFUSED_SHIP
  ELSE IF ship_in_view_needs_contact: ACQUIRE_TARGET
  ELSE IF has_island_target:
    IF is_at_island: CHOOSE_ISLAND
    ELSE: MOVE_BETWEEN_ISLANDS
  ELSE: CHOOSE_ISLAND
```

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

```text
SEQ:
  SEND_SCAM_LETTERS
  IF break_alliance_requested: BREAK_ALLIANCE
  ELSE IF alliance_offer_is_due: OFFER_ALLIANCE
  ELSE IF is_moored: SAIL_BETWEEN_ISLANDS
  ELSE IF has_island_target:
    IF is_at_target_island: MOOR_AT_ISLAND
    ELSE: SAIL_BETWEEN_ISLANDS
  ELSE: SAIL_BETWEEN_ISLANDS
```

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

### Ace

Ace cambia stato in base alla situazione, ma invia sempre lettere con indizi
falsi a tutte le navi avversarie ancora attive, fino a tre destinatari per
turno; se gli avversari sono più di tre, alterna i destinatari tra i turni.
Ogni lettera contiene quattro indizi diretti al Rick Cell. La demo inizia con
Ace e tre avversari in angoli diversi della mappa.

- **Explorer**: visita prima le isole più vicine e registra la raccolta di un
  indizio per ciascuna visita; la demo non simula il contenuto effettivo degli
  indizi.
- **Pirate**: sceglie una nave visibile con meno scafo e la attacca subito,
  avvicinandosi se è fuori portata.
- **Survivor**: con uno scafo rimasto evita i combattimenti, fugge dalle navi
  entro il raggio di bombardamento più una casella e cerca un'isola
  raggiungibile con una casella d'ormeggio fuori dal raggio di bombardamento di
  tutte le navi nemiche; il raggio visivo non è considerato una zona pericolosa.
  Ormeggiandosi recupera un punto scafo.
- **Stalker**: usa il comportamento dello Stalker descritto sopra.
- **Traitor**: usa il comportamento del Traitor descritto sopra; l'alleato
  accettato diventa il bersaglio del tradimento.
- **Ally**: propone un'alleanza a una nave avversaria attiva scelta a caso. In
  questa demo la proposta viene accettata, perciò lo stato successivo è
  Traitor. Se non ci sono alleati né avversari attivi, Ace passa a Explorer.

La selezione ha questa priorità: dal round 300 Ace passa a Explorer;
lo stato Survivor si attiva con uno scafo o meno.

```text
SEQ:
  SEND_SCAM_LETTERS
  IF GAME_ALMOST_OVER: EXPLORER
  ELSE IF LOW_LIFE: SURVIVOR
  ELSE IF SHIP_IN_VIEW:
    IF VISIBLE_SHIP_HAS_LESS_HULL: PIRATE
    ELSE: STALKER
  ELSE IF HAS_ALLY: TRAITOR
  ELSE IF ENEMIES_REMAIN: ALLY
  ELSE: EXPLORER
```

**Evento 1** fa apparire un avversario con poco scafo nel campo visivo; **2**
fa apparire una nave nel campo visivo e danneggia Ace; **3** cura Ace al massimo;
**4** fa apparire una nave che si muove casualmente, con lo stesso scafo di Ace;
**5** fa apparire una nave fuori dal campo visivo; **6** porta il round a 299,
così il successivo avanzamento raggiunge il round 300 e attiva Explorer.
La demo parte senza avversari: le navi vengono create soltanto con gli eventi.

## Isole, vento e limiti della demo

Nel gioco le isole curano le navi. In queste demo comportamentali le isole sono
usate come destinazioni di pattuglia o di sosta. Il recupero dello scafo è
simulato soltanto quando Ace è nello stato Survivor; le altre demo non
implementano la guarigione.

Le navi si muovono soltanto sulle caselle d'acqua libera e non possono navigare
nella direzione del vento. Quando il vento impedisce una rotta diretta, la
console segnala che la nave sta seguendo un percorso alternativo.
