//! UI strings. English keys; French when `BASECRAFT_LANG` or `LANG` starts
//! with "fr" (desktop) or when the browser language is French (web).

use std::sync::OnceLock;

thread_local! {
    /// Edit › Preferences › Language: `None` follows the system.
    static LANGUAGE: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

/// Sets the interface language: `Some(true)` French, `Some(false)`
/// English, `None` the system's. For the UI thread (where egui draws).
pub fn set_french(fr: Option<bool>) {
    LANGUAGE.with(|l| l.set(fr));
}

/// The system's language is French.
pub fn system_french() -> bool {
    static FR: OnceLock<bool> = OnceLock::new();
    *FR.get_or_init(|| {
        #[cfg(target_arch = "wasm32")]
        if let Some(l) = web_sys::window().and_then(|w| w.navigator().language()) {
            return l.to_lowercase().starts_with("fr");
        }
        ["BASECRAFT_LANG", "LANG", "LC_ALL"]
            .iter()
            .filter_map(|v| std::env::var(v).ok())
            .any(|v| v.to_lowercase().starts_with("fr"))
    })
}

/// The interface is in French (the preference, else the system's language).
pub fn french() -> bool {
    LANGUAGE.with(|l| l.get()).unwrap_or_else(system_french)
}

pub fn tr(key: &'static str) -> &'static str {
    if !french() {
        return key;
    }
    match key {
        "<No Access>" => "<Accès refusé>",
        "File" => "Fichier",
        "Edit" => "Edition",
        "View" => "Affichage",
        "Insert" => "Insertion",
        "Format" => "Format",
        "Records" => "Enregistrements",
        "Scripts" => "Scripts",
        "Tools" => "Outils",
        "Window" => "Fenêtre",
        "New Window" => "Nouvelle fenêtre",
        "Minimize Window" => "Réduire la fenêtre",
        "Tile Horizontally" => "Juxtaposition horizontale",
        "Tile Vertically" => "Juxtaposition verticale",
        "Cascade" => "Superposer",
        "Preview Mode" => "Mode Prévisualisation",
        "Count" => "Nombre",
        "Help" => "Aide",
        "Open…" => "Ouvrir…",
        "Close" => "Fermer",
        "Exit" => "Quitter",
        "Not implemented yet" => "Pas encore implémenté",
        "Picture or File…" => "Image ou fichier…",
        "Pictures" => "Images",
        "Insert Picture" => "Insérer image",
        "All Pictures" => "Toutes les images",
        "Insert Picture or File…" => "Insérer une image ou un fichier…",
        "Export Field Contents…" => "Exporter le contenu de la rubrique…",
        "Total" => "Total",
        "Unsorted" => "Non triés",
        "Show All" => "Afficher tout",
        "New Record" => "Nouvel enregistrement",
        "Delete Record" => "Supprimer l'enregistrement",
        "Find" => "Rechercher",
        "Sort" => "Trier",
        "Share" => "Partager",
        "Layout:" => "Modèle :",
        "View As:" => "Format affichage :",
        "Form" => "Formulaire",
        "List" => "Liste",
        "Table" => "Tableau",
        "Preview" => "Prévisualisation",
        "Edit Layout" => "Modifier modèle",
        "Browse Mode" => "Mode Utilisation",
        "Find Mode" => "Mode Recherche",
        "Delete Record…" => "Supprimer l'enregistrement…",
        "Show All Records" => "Afficher tous les enregistrements",
        "Sorted" => "Triés",
        "Perform Find" => "Exécuter la recherche",
        "Cancel" => "Annuler",
        "Unsaved changes" => "Modifications non enregistrées",
        "Save" => "Enregistrer",
        "Data Viewer" => "Visualiseur de données",
        "Error" => "Erreur",
        "Expression" => "Expression",
        "Value" => "Valeur",
        "Add" => "Ajouter",
        "Calculation, e.g. Get ( FoundCount )" => "Calcul, p. ex. Get ( FoundCount )",
        "Page" => "Page",
        "Exit Preview" => "Quitter Prévisualisation",
        "No scripts" => "Aucun script",
        "Script error" => "Erreur de script",
        "Show Omitted Only" => "Afficher enreg. ignorés uniq.",
        "Omit Record" => "Ignorer l'enregistrement",
        "Request" => "Requête",
        "New Request" => "Nouvelle requête",
        "Omit" => "Ignorer",
        "must not be empty." => "doit contenir une valeur.",
        "must contain a unique value." => "doit contenir une valeur unique.",
        "must contain an existing value." => "doit contenir une valeur existante.",
        "must contain a number." => "doit contenir un nombre.",
        "must contain a date with a four-digit year." => {
            "doit contenir une date avec une année à quatre chiffres."
        }
        "must contain a time of day." => "doit contenir une heure du jour.",
        "must contain a value in the range" => "doit contenir une valeur comprise entre",
        "does not pass its validation calculation." => "ne satisfait pas son calcul de validation.",
        "must contain a value from the value list." => {
            "doit contenir une valeur de la liste de valeurs."
        }
        "must contain at most this many characters:" => {
            "doit contenir au plus ce nombre de caractères :"
        }
        "Do you want to leave this field empty?" => "Voulez-vous laisser cette rubrique vide ?",
        "Revert Record" => "Rétablir l'enregistrement",
        "Revert Field" => "Rétablir la rubrique",
        "Today: " => "Aujourd'hui : ",
        "Save layout changes automatically (do not ask)" => {
            "Enregistrer automatiquement les modifications de modèle (sans confirmation)"
        }
        "Yes" => "Oui",
        "No" => "Non",
        "Save a Copy As…" => "Enregistrer une copie sous…",
        "Save a Copy as XML…" => "Enregistrer une copie au format XML…",
        "copy of current file" => "copie conforme",
        "compacted copy (smaller)" => "copie compactée (plus petite)",
        "clone (no records)" => "clone (sans enregistrement)",
        "self-contained copy (single file)" => "copie autonome (fichier unique)",
        "Print…" => "Imprimer…",
        "Layout Mode" => "Mode Modèle",
        "Exit Layout" => "Quitter modèle",
        "New Layout/Report" => "Nouveau modèle/rapport",
        "Layout Setup…" => "Configuration du modèle…",
        "Layout Setup" => "Configuration du modèle",
        "Layout Name" => "Nom du modèle",
        "Computer" => "Ordinateur",
        "Touch Device" => "App. tactile",
        "Printer" => "Imprimante",
        "Finish" => "Terminer",
        "Portrait" => "Portrait",
        "Landscape" => "Paysage",
        "Show records from" => "Afficher les enregistrements de",
        "Labels" => "Etiquettes",
        "Envelopes" => "Enveloppes",
        "Label layout" => "Modèle d'étiquettes",
        "Other label size" => "Autre",
        "Labels across the page" => "Etiquettes par rangée",
        "Width (cm)" => "Largeur (cm)",
        "Height (cm)" => "Hauteur (cm)",
        "Fixed page margins" => "Marges fixes",
        "Contents" => "Contenu",
        "Add Field" => "Ajouter une rubrique",
        "Layout width" => "Largeur du modèle",
        "Don't Save" => "Ne pas enregistrer",
        "Inspector" => "Inspecteur",
        "Left margin" => "Marge gauche",
        "Portal" => "Portail",
        "Grey band above the page" => "Bande grise au-dessus de la page",
        "Selection tool" => "Outil de sélection",
        "Text tool" => "Outil Texte",
        "Field tool" => "Outil Champ",
        "Rectangle tool" => "Outil Rectangle",
        "Line tool" => "Outil Trait",
        "Button tool" => "Outil Bouton",
        "Undo" => "Annuler",
        "Redo" => "Rétablir",
        "Delete" => "Supprimer",
        "Select All" => "Tout sélectionner",
        "Position" => "Position",
        "Appearance" => "Apparence",
        "Data" => "Données",
        "Name" => "Nom",
        "Left" => "Gauche",
        "Top" => "Haut",
        "Right" => "Droite",
        "Bottom" => "Bas",
        "Width" => "Largeur",
        "Height" => "Hauteur",
        "No objects selected" => "Aucun objet sélectionné",
        "objects selected" => "objets sélectionnés",
        "Style" => "Style",
        "Default" => "Par défaut",
        "Fill" => "Remplissage",
        "Border" => "Bordure",
        "Text color" => "Couleur du texte",
        "Use the style's value" => "Utiliser la valeur du style",
        "Field" => "Champ",
        "No field selected" => "Aucun champ sélectionné",
        "Control style" => "Style de contrôle",
        "Edit box" => "Zone de modification",
        "Drop-down list" => "Liste déroulante",
        "Pop-up menu" => "Menu local",
        "Checkbox set" => "Ensemble de cases à cocher",
        "Value list" => "Liste de valeurs",
        "<None>" => "<Aucune>",
        "Specify Field" => "Rubrique",
        "Create label" => "Adjoindre le titre",
        "Button Setup" => "Paramétrage du bouton",
        "Button" => "Bouton",
        "Label" => "Libellé",
        "Go to Layout" => "Aller au modèle",
        "Perform Script" => "Exécuter script",
        "Text" => "Texte",
        "Layout" => "Modèle",
        "Header" => "En-tête",
        "Leading Grand Summary" => "Récapitulatif d'en-tête",
        "Sub-summary" => "Sous-récapitulatif",
        "Body" => "Corps",
        "Trailing Grand Summary" => "Récapitulatif de pied de page",
        "Footer" => "Pied de page",
        "Title Header" => "En-tête initial",
        "Title Footer" => "Pied de page initial",
        "Top Navigation" => "Navigation de haut de page",
        "Bottom Navigation" => "Navigation de bas de page",
        "Part" => "Partie",
        "Trailing Sub-summary" => "Sous-récapitulatif en fin",
        "BaseCraft layout objects" => "Objets de modèle BaseCraft",
        "Oval tool" => "Outil Ovale",
        "Portal tool" => "Outil Tableau externe",
        "Tab control tool" => "Outil Contrôle onglet",
        "Rulers" => "Règles",
        "Grid" => "Grille",
        "Snap to grid" => "Aligner sur la grille",
        "Field…" => "Rubrique…",
        "Portal…" => "Tableau externe…",
        "Tab Control…" => "Contrôle onglet…",
        "Button…" => "Bouton…",
        "Line" => "Trait",
        "Rectangle" => "Rectangle",
        "Oval" => "Ovale",
        "Part…" => "Partie…",
        "Layouts" => "Modèles",
        "Arrange" => "Organiser",
        "Cut" => "Couper",
        "Copy" => "Copie",
        "Paste" => "Coller",
        "Bring to Front" => "Mettre au premier plan",
        "Bring Forward" => "Avancer",
        "Send Backward" => "Reculer",
        "Send to Back" => "Mettre à l'arrière-plan",
        "Align" => "Aligner",
        "Left Edges" => "Bords gauches",
        "Centers (horizontally)" => "Centres (horizontalement)",
        "Right Edges" => "Bords droits",
        "Top Edges" => "Bords supérieurs",
        "Centers (vertically)" => "Centres (verticalement)",
        "Bottom Edges" => "Bords inférieurs",
        "Distribute" => "Espacer",
        "Horizontally" => "Horizontalement",
        "Vertically" => "Verticalement",
        "Resize To" => "Redimensionner",
        "Smallest Width" => "Largeur minimale",
        "Smallest Height" => "Hauteur minimale",
        "Smallest Width and Height" => "Largeur et hauteur minimales",
        "Largest Width" => "Largeur maximale",
        "Largest Height" => "Hauteur maximale",
        "Largest Width and Height" => "Largeur et hauteur maximales",
        "Group" => "Associer",
        "Ungroup" => "Dissocier",
        "Lock" => "Verrouiller",
        "Unlock" => "Déverrouiller",
        "New Layout/Report…" => "Nouveau modèle/rapport…",
        "Duplicate Layout" => "Dupliquer le modèle",
        "Delete Layout…" => "Supprimer le modèle…",
        "Styles" => "Styles",
        "Sorted by" => "Trié par",
        "Delete Part" => "Supprimer la partie",
        "Autosizing" => "Dimensionnement automatique",
        "Sliding & visibility" => "Glissement et visibilité",
        "Slide left" => "Glisser vers la gauche",
        "Slide up" => "Glisser vers le haut",
        "Hide when printing" => "Masquer à l'impression",
        "Theme" => "Thème",
        "None" => "Aucun",
        "Solid" => "Continu",
        "Dashed" => "Tirets",
        "Dotted" => "Pointillés",
        "Double" => "Double",
        "Radius" => "Rayon",
        "Font" => "Police",
        "Size" => "Taille",
        "Bold" => "Gras",
        "Condition on" => "Condition activée",
        "Italic" => "Italique",
        "Underline" => "Souligné",
        "Strikethrough" => "Barré",
        "Color" => "Couleur",
        "Align Left" => "Aligner à gauche",
        "Center" => "Centrer",
        "Align Right" => "Aligner à droite",
        "Justify" => "Justifier",
        "Radio button set" => "Ensemble de boutons radio",
        "Drop-down calendar" => "Calendrier déroulant",
        "Data formatting" => "Formatage des données",
        "As entered (formats are kept, not edited yet)" => {
            "Tel que saisi (les formats sont conservés, pas encore modifiables)"
        }
        "Show related records from" => "Afficher enreg. de :",
        "Initial row" => "Rangée initiale",
        "Number of rows" => "Nombre de rangées",
        "<Select>" => "<Sélectionner>",
        "Add Fields to Portal" => "Ajouter des rubriques à la table externe",
        "Available Fields" => "Rubriques disponibles",
        "Included Fields" => "Rubriques incluses",
        "Move" => "Ajouter",
        "Move All" => "Ajouter tout",
        "Clear All" => "Tout effacer",
        "Portal Setup" => "Table externe",
        "Specify…" => "Définir...",
        "Current Table" => "Table active",
        "Related Tables" => "Tables liées",
        "Unrelated Tables" => "Tables non liées",
        "Allow deletion of portal records" => {
            "Autoriser la suppression des enregistrements de la table externe"
        }
        "Show vertical scroll bar" => "Barre de défilement vertical",
        "Show scroll bar:" => "Afficher la barre de défilement :",
        "Always" => "Systématiquement",
        "When scrolling" => "Pendant le défilement",
        "Reset scroll bar when exiting record" => {
            "Réinitialiser la barre de défilement en quittant un enregistrement"
        }
        "Initial row:" => "Rangée initiale :",
        "Number of rows:" => "Nombre de rangées :",
        "Use alternate row state" => "Utiliser l'état rangée alternée",
        "Use active row state" => "Utiliser l'état rangée active",
        "The value must be between 1 and 1000 inclusive." => {
            "La valeur doit être comprise entre 1 et 1000 inclus."
        }
        "This operation could not be completed because the target field is not modifiable." => {
            "Impossible d'effectuer cette opération car cette rubrique n'est pas modifiable."
        }
        "Sort portal records" => "Trier les enregistrements de la table externe",
        "Descending order" => "Ordre décroissant",
        "Filter portal records" => "Filtrer les enregistrements de la table externe",
        "Tab Control Setup" => "Configuration du contrôle onglet",
        "Tabs (one per line)" => "Onglets (un par ligne)",
        "Part Definition" => "Définition de la partie",
        "When sorted by" => "Lors du tri par",
        "Tab 1" => "Onglet 1",
        "Tab 2" => "Onglet 2",
        "A file needs at least one layout." => "Un fichier doit avoir au moins un modèle.",
        "Script Workspace" => "Espace de travail de script",
        "Script Workspace…" => "Espace de travail de script…",
        "New Script" => "Nouveau script",
        "Rename" => "Renommer",
        "Delete Script" => "Supprimer le script",
        "Run" => "Exécuter",
        "Steps" => "Actions",
        "Search" => "Rechercher",
        "Search functions" => "Rechercher une fonction",
        "Control" => "Contrôle",
        "Navigation" => "Navigation",
        "Editing" => "Edition",
        "Fields" => "Rubriques",
        "Found Sets" => "Enr. trouvés",
        "Windows" => "Fenêtres",
        "Files" => "Fichiers",
        "Accounts" => "Comptes",
        "Miscellaneous" => "Divers",
        "Other" => "Autres",
        "Add criterion" => "Ajouter un critère",
        "Add sort field" => "Ajouter une rubrique de tri",
        "Add steps from the list on the right" => "Ajoutez des actions depuis la liste de droite",
        "By Calculation" => "Par calcul",
        "Calculation:" => "Calcul :",
        "Commit data" => "Valider les données",
        "Continue" => "Continuer",
        "Descending" => "Ordre décroissant",
        "Disable/Enable" => "Désactiver/Activer",
        "Duplicate" => "Dupliquer",
        "Duration:" => "Durée :",
        "Editing this step's options is not supported yet" => {
            "La modification des options de cette action n'est pas encore prise en charge"
        }
        "Exit after last" => "Sortie après dernière",
        "Field:" => "Rubrique :",
        "First" => "Premier",
        "Last" => "Dernier",
        "Previous" => "Précédent",
        "Next" => "Suivant",
        "Flush cached external data" => "Vider les données externes mises en cache",
        "Flush cached join results" => "Vider résultats de jointure en mémoire cache",
        "Folder" => "Dossier",
        "For duration (seconds)" => "Pendant une durée (secondes)",
        "Input field:" => "Rubrique de saisie :",
        "Label:" => "Libellé :",
        "Layout Name by calculation" => "Nom du modèle par calcul",
        "Layout Number by calculation" => "Numéro du modèle par calcul",
        "original layout" => "modèle d'origine",
        "Message:" => "Message :",
        "Move Up" => "Monter",
        "Move Down" => "Descendre",
        "Name:" => "Nom :",
        "No script selected" => "Aucun script sélectionné",
        "Object Name:" => "Nom d'objet :",
        "On" => "Activé",
        "Override ESS locking conflicts" => "Forcer la validation",
        "Parameter:" => "Paramètre :",
        "Pause" => "Pause",
        "Repetition:" => "Répétition :",
        "Result:" => "Résultat :",
        "Script paused" => "Script en pause",
        "Script:" => "Script :",
        "Select a step to edit its options" => "Sélectionnez une action pour modifier ses options",
        "Select entire contents" => "Sélectionner tout le contenu",
        "Select/perform" => "Sélectionner/exécuter",
        "Skip data entry validation" => "Ignorer la validation lors de la saisie des données",
        "Specify Calculation" => "Indiquer le calcul",
        "Specify find requests" => "Indiquer les requêtes",
        "Specify sort order" => "Indiquer l'ordre de tri",
        "This step has no options" => "Cette action n'a pas d'options",
        "Title:" => "Titre :",
        "Value:" => "Valeur :",
        "Variable names start with $ or $$" => "Les noms de variables commencent par $ ou $$",
        "With dialog" => "Avec boîte de dialogue",
        "or variable:" => "ou variable :",
        // Layout mode: objects, Inspector, charts, web viewers.
        "Active segment" => "Segment actif",
        "Add Series" => "Ajouter une série",
        "Add segment" => "Ajouter un segment",
        "Add…" => "Ajouter…",
        "Apply in Find mode" => "Appliquer en mode Recherche",
        "As entered" => "Tel que saisi",
        "Button bar" => "Barre de boutons",
        "Chart Setup" => "Configuration du graphique",
        "Chart Setup…" => "Configuration du graphique…",
        "Chart type" => "Type de graphique",
        "Chart tool" => "Outil Graphique",
        "Chart…" => "Graphique…",
        "Web viewer tool" => "Outil Visionneuse Web",
        "Web Viewer…" => "Visionneuse Web…",
        "Icon" => "Icône",
        "No icon" => "Aucune icône",
        "SVG file…" => "Fichier SVG…",
        "This SVG file cannot be drawn." => "Ce fichier SVG ne peut pas être dessiné.",
        "Icon size" => "Taille de l'icône",
        "Label only" => "Libellé uniquement",
        "Icon only" => "Icône uniquement",
        "Icon on top" => "Icône en haut",
        "Icon at bottom" => "Icône en bas",
        "Icon at left" => "Icône à gauche",
        "Icon at right" => "Icône à droite",
        "Conditional Formatting" => "Mise en forme conditionnelle",
        "Conditional Formatting…" => "Mise en forme conditionnelle…",
        "Currency symbol" => "Symbole monétaire",
        "Current Found Set" => "Ensemble trouvé actif",
        "Current Record (delimited data)" => "Enregistrement actif (données délimitées)",
        "Custom" => "Personnalisé",
        "Data source" => "Source de données",
        "Decimal" => "Décimal",
        "Fill color" => "Couleur de remplissage",
        "Formula is" => "La formule est",
        "Graphic format" => "Format graphique",
        "Hide object when" => "Masquer l'objet si",
        "Negative" => "Négatif",
        "Non-zero" => "Non nul",
        "Number" => "Nombre",
        "Object" => "Objet",
        "Open" => "Ouvrir",
        "Open in Browser…" => "Ouvrir dans le navigateur…",
        "Open this address in your web browser?" => {
            "Ouvrir cette adresse dans votre navigateur Web ?"
        }
        "Placeholder text" => "Texte indicatif",
        "Popover" => "Fenêtre contextuelle",
        "Slide Control" => "Contrôle diapositive",
        "Show navigation dots" => "Afficher les points de navigation",
        "Enable swipe gestures" => "Activer les gestes de balayage",
        "Animate panel changes" => "Animer les changements de panneau",
        "Navigation dot size" => "Taille des points de navigation",
        "Panel names" => "Noms des panneaux",
        "Panel" => "Panneau",
        "Show title bar" => "Afficher la barre de titre",
        "Popover button" => "Bouton de fenêtre contextuelle",
        "Related Records" => "Enregistrements liés",
        "Remove" => "Supprimer",
        "Separator" => "Séparateur",
        "Series" => "Série",
        "Series name" => "Nom de la série",
        "Set Tab Order" => "Définir l'ordre de tabulation",
        // LAY-06 v1.10 §2.2.1, VIS-78.
        "Tab Order" => "Ordre de tabulation",
        "Tab order arrow" => "Flèche d'ordre de tabulation",
        "Add remaining:" => "Ajouter restant :",
        "Remove:" => "Supprimer :",
        "Objects" => "Objets",
        "Fields only" => "Rubriques uniquement",
        "Buttons only" => "Boutons uniquement",
        "All fields" => "Toutes les rubriques",
        "All buttons" => "Tous les boutons",
        "Set Tab Order…" => "Définir l'ordre de tabulation…",
        "Set data formats" => "Définir les formats de données",
        "Show data points on chart" => "Afficher les points de données sur le graphique",
        "Show legend" => "Afficher la légende",
        "Major grid" => "Quadrillage principal",
        "Change Theme" => "Modifier le thème",
        "Custom themes" => "Personnalisés",
        "Import Themes…" => "Importer thèmes…",
        "Import Themes..." => "Importer thèmes...",
        "Themes" => "Thèmes",
        "Theme preview not found" => "Aperçu de thème introuvable",
        "Import Themes" => "Importer thèmes",
        "Themes in" => "Thèmes dans",
        "Save as New Style…" => "Enreg. sous Nv style…",
        "Set Style Name" => "Définir le nom du style",
        "Enter a name for the style:" => "Entrer un nom pour le style :",
        "Set Theme Name" => "Définir le nom du thème",
        "Enter a name for the theme:" => "Entrer un nom pour le thème :",
        "Save Changes to Current Style" => "Enregistrer modif. dans style actuel",
        "Rename Style…" => "Renommer style…",
        "Revert Changes to Style" => "Restaurer modif. dans Style",
        "Delete Style" => "Supprimer style",
        "Save Changes to Theme" => "Enreg. modif. dans thème",
        "Save as New Theme…" => "Enreg. sous nv thème…",
        "Rename Theme…" => "Renommer thème…",
        "Revert Theme Changes" => "Restaurer modifications thème",
        "Changes will apply to all layouts using this theme. This action cannot be undone." => {
            "Les changements s'appliqueront à tous les modèles utilisant ce thème. Impossible d'annuler cette action."
        }
        "Don't show again" => "Ne plus afficher",
        "Only a BaseCraft theme takes new styles." => {
            "Seul un thème BaseCraft reçoit de nouveaux styles."
        }
        "Values" => "Valeurs",
        "Percentages" => "Pourcentages",
        "Decimal places" => "Décimales",
        "Sort related records by" => "Ordre de tri des enregistrements liés",
        "Add Sort Field" => "Ajouter une rubrique de tri",
        "Slide control" => "Contrôle diapositive",
        "Specify a calculation for each series." => "Indiquez un calcul pour chaque série.",
        "Tab control" => "Contrôle onglet",
        "Thousands" => "Milliers",
        "Time" => "Heure",
        "Tooltip" => "Info-bulle",
        "Web Viewer" => "Visionneuse Web",
        "Web viewer" => "Visionneuse Web",
        "Web Viewer Setup" => "Configuration de Web Viewer",
        "Choose a website, then specify the values the website uses to display a web page. Use values from a constant, a field or a calculation. You can also choose a custom web address and build your own expression." => {
            "Choisissez un site Web, puis spécifiez les valeurs utilisées par le site pour afficher une page Web. Utilisez les valeurs d'une constante, d'une rubrique ou d'une expression calculée. Vous pouvez également choisir une adresse Web personnalisée et créer votre propre expression."
        }
        "Choose a Website" => "Choisir un site Web",
        "Website list" => "Liste des sites Web",
        "Custom Web Address" => "Adresse Web personnalisée",
        "Learn more..." => "En savoir plus...",
        "Web Address" => "Adresse Web",
        "Specify..." => "Définir...",
        "Web Viewer Setup…" => "Configuration de la visionneuse Web…",
        "Web address" => "Adresse Web",
        "Web address (a calculation):" => "Adresse Web (un calcul) :",
        "Zero" => "Zéro",
        "and" => "et",
        "Breakpoint" => "Point d'arrêt",
        // Chart Setup.
        "SAMPLE DATA" => "EXEMPLE DE DONNÉES",
        "Radius data" => "Données du rayon",
        "Label data" => "Données des étiquettes",
        "Chart style" => "Style du graphique",
        "Solid - Flat" => "Plein - Plat",
        "Shaded - Flat" => "Ombré - Plat",
        "Solid - 3D" => "Plein - 3D",
        "Shaded - 3D" => "Ombré - 3D",
        "Color scheme" => "Thème de couleurs",
        "FileMaker Colors" => "Couleurs FileMaker",
        "Earth" => "Terre",
        "Chart background" => "Arrière-plan du graphique",
        "Solid fill" => "Fond plein",
        "Background color" => "Couleur de l'arrière-plan",
        "Legend position" => "Position de la légende",
        "Legend frame" => "Cadre de la légende",
        "No frame" => "Aucun cadre",
        "Rectangular frame" => "Cadre rectangulaire",
        "Frame color" => "Couleur du cadre",
        "Legend background" => "Fond de la légende",
        "Show values on chart" => "Afficher les valeurs sur le graphique",
        "Column" => "Colonnes",
        "Bar" => "Barres",
        "Area" => "Aires",
        "Pie" => "Secteurs",
        "Positive/Negative" => "Positif/Négatif",
        "Stacked Column" => "Colonnes empilées",
        "Stacked Bar" => "Barres empilées",
        "Bubble" => "Bulles",
        "Scatter" => "Nuage de points",
        "Title" => "Titre",
        "X-axis title" => "Titre de l'axe des X",
        "Y-axis title" => "Titre de l'axe des Y",
        "X-axis data" => "Données de l'axe des X",
        // Web Viewer Setup.
        "Allow interaction with web viewer content" => {
            "Autoriser l'interaction avec le contenu du Web Viewer"
        }
        "Allow JavaScript to perform FileMaker scripts" => {
            "Autoriser JavaScript à exécuter des scripts FileMaker"
        }
        "Display content in Find mode" => "Afficher le contenu en mode Recherche",
        "Display progress bar" => "Afficher la barre de progression",
        "Display status messages" => "Afficher les messages d'état",
        "Automatically encode URL" => "Encoder automatiquement l'URL",
        // Conditional Formatting.
        "Value is between" => "La valeur est comprise entre",
        "Value is not between" => "La valeur n'est pas comprise entre",
        "Value is equal to" => "La valeur est égale à",
        "Value is not equal to" => "La valeur n'est pas égale à",
        "Value is greater than" => "La valeur est supérieure à",
        "Value is less than" => "La valeur est inférieure à",
        "Value is greater than or equal to" => "La valeur est supérieure ou égale à",
        "Value is less than or equal to" => "La valeur est inférieure ou égale à",
        "Value is containing" => "La valeur contient",
        "Value is not containing" => "La valeur ne contient pas",
        "Value is beginning with" => "La valeur commence par",
        "Value is ending with" => "La valeur se termine par",
        "Value is empty" => "La valeur est vide",
        "Value is before today" => "La valeur est antérieure à aujourd'hui",
        "Value is today" => "La valeur est aujourd'hui",
        "Value is after today" => "La valeur est postérieure à aujourd'hui",
        "Value is more than x days after" => "La valeur est postérieure de plus de x jours",
        "Value is more than x days before" => "La valeur est antérieure de plus de x jours",
        "Value is less than x days after" => "La valeur est postérieure de moins de x jours",
        "Value is less than x days before" => "La valeur est antérieure de moins de x jours",
        // Data formats.
        "General" => "Général",
        "Currency" => "Devise",
        "Percent" => "Pourcentage",
        "Boolean" => "Booléen",
        "Fixed number of decimal digits" => "Nombre fixe de décimales",
        "Use thousands separator" => "Utiliser le séparateur des milliers",
        "Use system separators" => "Utiliser les séparateurs du système",
        "Leading" => "Devant",
        "Negative in red" => "Négatif en rouge",
        "Hide zero" => "Masquer le zéro",
        "Day" => "Jour",
        "Weekday (abbreviated)" => "Jour de la semaine (abrégé)",
        "Weekday" => "Jour de la semaine",
        "Month (number)" => "Mois (nombre)",
        "Month (abbreviated)" => "Mois (abrégé)",
        "Month" => "Mois",
        "Year (2 digits)" => "Année (2 chiffres)",
        "Year (4 digits)" => "Année (4 chiffres)",
        "Quarter (short)" => "Trimestre (court)",
        "Quarter" => "Trimestre",
        "Leading zero" => "Zéro initial",
        "Leading space" => "Espace initial",
        "Hours" => "Heures",
        "Minutes" => "Minutes",
        "Seconds" => "Secondes",
        "24-hour" => "24 heures",
        "Minutes and seconds" => "Minutes et secondes",
        "Only objects directly above" => "Uniquement les objets situés juste au-dessus",
        "Also resize enclosing part" => "Redimensionner aussi la partie englobante",
        // Drop-down calendar.
        "January" => "janvier",
        "February" => "février",
        "March" => "mars",
        "April" => "avril",
        "May" => "mai",
        "June" => "juin",
        "July" => "juillet",
        "August" => "août",
        "September" => "septembre",
        "October" => "octobre",
        "November" => "novembre",
        "December" => "décembre",
        other => other,
    }
}

/// FileMaker's question when leaving a modified layout.
pub fn save_layout_question() -> &'static str {
    if french() {
        "Souhaitez-vous enregistrer les modifications de ce modèle ?"
    } else {
        "Save changes to this layout?"
    }
}

/// 🔸 Closing a file whose changes could not be written by themselves (a
/// new file never saved, a read-only file, the browser). FileMaker names a
/// file when it is created and writes as it goes, so it has no such
/// question; worded after the layout question above.
pub fn close_file_question(name: &str) -> String {
    if french() {
        format!(
            "Enregistrer les modifications apportées au fichier « {name} » avant de le fermer ?"
        )
    } else {
        format!("Save changes to the file \u{201C}{name}\u{201D} before closing?")
    }
}

/// 🔸 Closing the Script Workspace with unsaved scripts (no spec gives
/// FileMaker's text; REC-07 §2.1 gives a similar question when a script is
/// run).
pub fn close_workspace_question() -> &'static str {
    if french() {
        "Enregistrer les modifications apportées aux scripts avant de fermer l'espace de travail des scripts ?"
    } else {
        "Save changes to the scripts before closing the Script Workspace?"
    }
}

/// Layouts › Delete Layout's question.
pub fn delete_layout_question() -> &'static str {
    if french() {
        "Souhaitez-vous supprimer définitivement ce modèle\u{a0}?"
    } else {
        "Permanently delete this layout?"
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        browse, controls, custom_functions, debugger, editing, launch, layout_setup,
        manage_layouts, prefs, records, recover_ui, remote_ui, script_ui, security_ui, toolbar,
        value_lists_ui, views,
    };

    /// Words FileMaker's French UI spells like the English.
    const SAME: &[&str] = &[
        "Format",
        // FND-08 §2.3.1: the request list's column.
        "Action",
        // VIS-87: FileMaker's French check box reads « Action: » too.
        "Action:",
        // IO-05 §2.3: the SELECT tab's list.
        "Tables",
        // APP-03 §2.4: the cache intervals read the same.
        "10 minutes",
        "15 minutes",
        "30 minutes",
        "Index",
        // VIS-61: FileMaker keeps the debugger's name in English.
        "Script Debugger",
        "Expression",
        "Normal",
        "Double",
        "Condition",
        "Scripts",
        "Script",
        "Total",
        "Pause",
        "OK",
        "Plug-ins",
        "Message",
        "Options",
        "Date",
        "Type",
        "Description",
        "Images",
        "Signature",
        "Web",
        "Local",
        "Excel",
        "JSON",
        "CSV",
        "XML",
        "HTML",
        "Action…",
        "Segment",
        "Minimum",
        "Page",
        "Pages",
        "SOURCE",
        "Points",
        "modifiable",
        "occurrence(s)",
        "Position",
    ];

    type Tr = fn(&'static str) -> &'static str;

    /// The translator a `[module::]name(` call reaches from `file`.
    fn translator(file: &str, module: Option<&str>, name: &str) -> Tr {
        let m = module
            .filter(|m| !matches!(*m, "self" | "crate"))
            .unwrap_or(file);
        match (name, m) {
            ("tr", _) => super::tr,
            ("tv", _) => views::tv,
            ("tx", "editing") => editing::tx,
            ("tx", _) | ("item", "toolbar") => toolbar::tx,
            (_, "browse") => browse::t,
            (_, "controls") => controls::t,
            (_, "custom_functions") => custom_functions::t,
            (_, "custom_menus_ui") => crate::custom_menus_ui::t,
            (_, "debugger") => debugger::t,
            (_, "launch") => launch::t,
            (_, "layout_setup") => layout_setup::t,
            (_, "prefs") => prefs::t,
            (_, "records") => records::t,
            (_, "recover_ui") => recover_ui::t,
            (_, "remote_ui") => remote_ui::t,
            (_, "script_ui") => script_ui::t,
            (_, "security_ui") => security_ui::t,
            (_, "value_lists_ui") => value_lists_ui::t,
            (_, "manage_layouts") => manage_layouts::t,
            (_, "parts_ui") => crate::design::parts_ui::t,
            (_, "controls_ui") => crate::design::controls_ui::t,
            (_, "panes") => crate::design::panes::t,
            (_, "report") => crate::design::report::t,
            (_, "layout_toolbar") => crate::layout_toolbar::t,
            _ => panic!("no translator for {m}::{name} in {file}"),
        }
    }

    fn ident_start(s: &str) -> usize {
        s.rfind(|c: char| !(c.is_alphanumeric() || c == '_'))
            .map_or(0, |j| j + 1)
    }

    /// Every `tr("…")` / `t("…")` / `tx("…")` / `tv("…")` literal in the
    /// app's non-test source has a French entry.
    #[test]
    fn every_ui_literal_has_french() {
        super::set_french(Some(true));
        let mut files = Vec::new();
        let mut dirs = vec![std::path::PathBuf::from(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/src"
        ))];
        while let Some(d) = dirs.pop() {
            for e in std::fs::read_dir(d).unwrap().flatten() {
                let p = e.path();
                if p.is_dir() {
                    dirs.push(p);
                } else if p.extension().is_some_and(|x| x == "rs")
                    && !p.to_string_lossy().contains("tests")
                {
                    files.push(p);
                }
            }
        }
        let mut missing = std::collections::BTreeSet::new();
        for p in files {
            // The Records and Requests menus' `item(ui, "…", …)` translate too.
            let full = std::fs::read_to_string(&p)
                .unwrap()
                .replace("\r\n", "\n")
                .replace("item(ui, \"", "item(\"");
            let src = full
                .split("\n#[cfg(test)]\nmod ")
                .next()
                .unwrap_or_default();
            let stem = p.file_stem().unwrap().to_string_lossy().into_owned();
            for (i, _) in src.match_indices("(\"") {
                let head = &src[..i];
                let start = ident_start(head);
                let name = &head[start..];
                if !matches!(name, "tr" | "t" | "tx" | "tv" | "item") {
                    continue;
                }
                let before = &head[..start];
                if before.ends_with('.') {
                    continue; // a method, not a translator
                }
                let module = before.strip_suffix("::").map(|b| &b[ident_start(b)..]);
                let rest = &src[i + 2..];
                let Some(end) = rest.find('"') else { continue };
                let key = &rest[..end];
                // ponytail: escaped literals skipped; unescape them if any appear.
                if key.contains('\\')
                    || !key.chars().any(char::is_alphabetic)
                    || SAME.contains(&key)
                {
                    continue;
                }
                let f = translator(&stem, module, name);
                let key: &'static str = key.to_string().leak();
                if f(key) == key {
                    missing.insert(format!("{stem}: {key}"));
                }
            }
        }
        super::set_french(None);
        let n = missing.len();
        let list: Vec<String> = missing.into_iter().collect();
        assert!(n == 0, "{n} untranslated:\n{}", list.join("\n"));
    }
}
