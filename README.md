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
azione. Il terminale mostra anche i controlli, gli eventi speciali disponibili
per la demo corrente e gli aggiornamenti di ogni turno o evento.

## Comportamenti delle navi

Oltre alla propria strategia, ogni nave può:

- raccogliere indizi sulle isole;
- analizzare gli indizi e distinguere quelli veri da quelli falsi;
- trovare percorsi verso le destinazioni;
- guarire e gestire il proprio stato.

Le demo mostrano solo una parte di queste capacità. Ace registra le visite alle
isole, ma non simula gli indizi; il recupero dello scafo è mostrato con Survivor.

### Camper

Il Camper raggiunge un'isola e vi resta fino a 10 turni. Se il percorso o
l'ormeggio non sono disponibili, cambia isola; se un nemico è a portata di
bombardamento, fugge. Spara ai nemici a portata e si sposta dopo ogni colpo.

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

Lo Stalker pattuglia le isole e segue le navi avvistate a distanza di
`raggio di bombardamento + 2`. Attacca se ...
- Il bersaglio ha visitato tre isole
- L'inseguimento dura 20 turni 
- Il bersaglio ha meno scafo. 

Se serve, prima si avvicina; dopo l'affondamento riprende la pattuglia.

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

### Traitor

Il Traitor propone alleanze alle navi avvistate. Se accettate, le segue e le
attacca; se rifiutate, le ricorda, non ripropone l'alleanza e fugge se si
avvicinano al raggio di bombardamento.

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


### Scammer

Lo Scammer viaggia tra le isole e invia fino a tre lettere per turno, ciascuna
con quattro indizi falsi diretti a una destinazione-esca.
Destinatari e contenuti sono registrati, ma gli indizi non vengono elaborati.
Ogni cinque turni può proporre un'alleanza alla nave visibile più vicina alla
stima del tesoro; nella demo le proposte vengono accettate.

In futuro lo Scammer conserverà gli indizi ricevuti, ma si fiderà solo di quelli
raccolti sulle isole. Se un messaggio li contraddice, ne segnerà il mittente
come bugiardo e ignorerà le sue informazioni. Questa fase non è implementata.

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

### Ace

Ace cambia strategia in base alla situazione e invia sempre lettere con indizi
falsi: fino a tre destinatari per turno, alternati se gli avversari sono di
più. La demo inizia con Ace da solo; gli eventi creano gli avversari.

- **Explorer**: visita le isole più vicine e registra le visite come raccolta
  di indizi; il contenuto degli indizi non è simulato.
- **Pirate**: attacca la nave visibile con meno scafo.
- **Survivor**: con uno scafo, fugge dai nemici entro una casella oltre il
  raggio di bombardamento e cerca un ormeggio fuori dal raggio di ogni nemico.
  Ormeggiandosi recupera uno scafo.
- **Stalker**: usa il comportamento dello Stalker descritto sopra.
- **Traitor**: tradisce l'alleato accettato.
- **Ally**: propone un'alleanza a un avversario casuale; nella demo viene
  accettata. Senza alleati o avversari attivi, Ace passa a Explorer.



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

