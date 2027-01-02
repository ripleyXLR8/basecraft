# Changelog

All notable changes to BaseCraft are listed here. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and versions follow
[Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.1.7] - 2027-01-02

### Added

- A tab control prints its tabs with their names, and a slide control its dots. Thank you to [@rhaksw](https://github.com/rhaksw) (#143).
- Spelling: another user dictionary (`.upr`) can be chosen or created. Word lists of Hunspell (`.dic`, base forms only) can be used.

### Changed

- A field's text stands where the file's theme has it, as in FileMaker. A theme that names no room around the text leaves none: in files made with BaseCraft 0.1.6 or older, the text of fields moves 6 points to the left and 3 up. Files made from now on keep their room. Thank you to [@rhaksw](https://github.com/rhaksw) (#147).
- Formulas are shown and read with the decimal separator in use. On a French computer, `1,5` is a number and `1.5` is refused, as in FileMaker.
- Combining marks of every script stay with their letter when characters and words are counted, and Lower and Proper write the Greek final sigma.
- `Get ( SystemVersion )` is 10.0 on Windows 11 too. `Get ( TemporaryPath )` is a folder of its own, deleted when BaseCraft quits.
- GetContainerAttribute gives `?` for an unknown attribute, or one that does not apply. VerifyContainer checks only files kept outside the database, and gives `?` for anything else.

### Fixed

- A new file made with BaseCraft shows its tabs, lines and slide control's dots in FileMaker too, and the text of its fields begins at the same place. Thank you to [@rhaksw](https://github.com/rhaksw) (#136).
- On a Mac, checkbox and radio button sets have as many rows as in FileMaker, boxes as large as the text, and columns as far apart. Thank you to [@rhaksw](https://github.com/rhaksw) (#137, #144).
- An open pop-up menu shows both fields of its value list, as the closed one does. Thank you to [@rhaksw](https://github.com/rhaksw) (#139).
- On a Mac, fonts that a file names by their PostScript name, such as Arial-BoldMT, show and print with their own face. Thank you to [@rhaksw](https://github.com/rhaksw) (#140).
- On a Mac, 🌐E opens the emoji picker instead of typing an e. Thank you to [@rhaksw](https://github.com/rhaksw) (#146).
- A long label on a popover button or in a button bar wraps, on screen and on paper. Thank you to [@rhaksw](https://github.com/rhaksw) (#141).
- A field whose name holds an operator, starts with a digit or is a function's name is written `${name}` in formulas. Before, changing another option of such a calculation field could change what it calculates.
- In French, a function's name is translated only when it is the whole name: a field named "Contenu message" works, and comments stay as they are.
- Formulas: `Let ( v = $x[Get ( ... )] ; v )` and empty `[ ]` lists are accepted, and a number with a huge exponent is refused at once. EvaluationError gives FileMaker's code for an unfinished formula.
- A file whose opening layout or file triggers have an identifier of 128 or more keeps its file options.
- Spelling: a user dictionary that can't be read is never overwritten, and words that another application added to it are kept.
- Spelling: Check Record and Check All read every repetition. Corrections keep the text's styles, and are refused with a message in a record that you may not change or that is open in another window.
- Spelling: more suggestions for longer words, and all of them can be chosen. Without a word list, the menu no longer offers corrections for every word.
- Preferences show the texts that were missing in the Memory and Plug-ins tabs.
- A date typed without its year, or with two digits, is indexed with the year of the computer's own clock. Before, it could be the wrong year for a few hours around New Year.
- A text of several lines keeps its lines when it is pasted into a field. Thank you to [@rhaksw](https://github.com/rhaksw) (#149).
- While a field is edited, its box grows downwards until all its lines show, as in FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#150, #152).
- Scripts get FileMaker's codes for Page Up (2) and Page Down (3), and on a Mac the function keys run keystroke triggers. Thank you to [@rhaksw](https://github.com/rhaksw) (#151).
- Tab, when no field is active, enters the first field (Shift+Tab: the last one). After a click on a check box or radio button, Tab goes to the next field.
- Alerts grow with their message, and very long messages scroll: the text no longer covers the buttons.
- Long texts in dialog boxes, such as the custom values of a value list, scroll.
- A long layout name no longer runs over the buttons beside the layout pop-up menu.
- Enter presses Done in Chart Setup.
- Manage Containers opens with no folder selected, so Delete cannot remove one by mistake.
- Greyed lists and text boxes look like FileMaker's, and a portal's scroll column shows the colour behind it.
- Copying and pasting script steps keeps their sort order, find requests, related table, import and export settings, data source, file paths and target variable, also between files.
- Copying and pasting fields keeps lookups, validation, "always evaluate", the index language and summary fields.
- Formulas with decimal numbers paste correctly on computers that use a decimal comma, and are copied with French function names in the French interface.
- Pasting in the Script Workspace tells you what could not be pasted.
- Account steps keep their options when pasted. Passwords are never copied: they must be entered again.
- Button icons, text alignment and border styles are exchanged with FileMaker.
- In copied and exported formulas, a field of the formula's own table is written as it was typed, without the table's name in front.
- Save a Copy as XML gives every step its English name, and includes the shortcuts of custom menus and the base folder of containers.
- Add-ons: installing one now brings its calculation fields, field options, script steps with their formulas, lines, rectangles, buttons and portals. What cannot be installed is listed.
- Add-ons: the scripts an add-on brings are no longer lost at the next save, and they never get full access privileges.
- Add-ons: the packages you create contain their formulas, and BaseCraft lists what a package cannot hold.
- Add-ons: uninstalling no longer leaves pieces behind. If your own layouts, scripts or fields use the add-on, BaseCraft says which and changes nothing. You can keep its tables and records.
- Add-ons: the window shows each add-on's description, author, tables, layouts and scripts, and scrolls.
- Save a Copy as Add-on Package shows a message when a file is missing, and accepts files that use a hosted data source.
- Conditional Formatting, Tab Control Setup, Web Viewer Setup, Button Setup and Chart Setup no longer change an object when you press OK without editing anything.
- Dialogs of Layout mode: a formula that is not valid is no longer lost. BaseCraft says what is wrong and keeps your text. In the French interface, these formulas use the French function names.
- Conditional Formatting: long lists scroll, and "Specify…" opens the calculation window.
- Button Setup: the script and its parameter are shown again when you edit a button, Cancel keeps the action, scripts can be filtered by folder, and a field can be made a button.
- Tab Control Setup: tab widths, positions and the front tab are kept when you rename, move or delete a tab.
- Web Viewer Setup: the options can be changed in the dialog.
- Number, date and time formats: scientific notation, the symbol's position, the colour of negative numbers, and the system's time format.
- Chart Setup: pie and bubble charts show their own settings, a new series is added after the current one, and the window can be resized. A new chart is 400 × 200 points.
- Inspector: pasting a style keeps the object's named style and its rotation.
- Inspector: you can set how an object looks when the mouse is over it, when it is pressed and when it is in focus.
- Inspector: a line style, width or colour set on several objects no longer changes their other line settings.
- Inspector: numbers keep three decimals, and use a comma in French.
- Inspector: the pencil buttons open the formula window for tooltips and "Hide object when".
- Inspector: sections can be folded, and the layout's width is shown when nothing is selected.
- Inspector: the theme and style menus also work from the Appearance tab, and turn red when there are unsaved changes.
- Inspector: the group buttons can add an object to a group or remove it.
- Portal Setup: the Portal tool opens the whole dialog, and portals are sorted and filtered in the same dialogs as elsewhere.
- Layout mode: a group follows the objects moved, resized or deleted inside it.
- Layout mode: a calculation typed in a text object is stored. One that is not valid stays in the text, and a message says so.
- Layout mode: the Field, Element, Format Painter and Aa buttons work, and the panes stay as you left them.
- New Layout/Report: List and Table layouts have their own parts, labels have four page margins, and cancelling no longer moves another layout.
- Manage Layouts: a layout can be opened while you are in Layout mode.
- Manage Database and Manage Custom Menus open from the layout dialogs that list them.
- Script triggers: a parameter that is not a valid calculation is no longer lost.
- Part Setup: long lists scroll, and the part you changed stays selected.
- A view set by a script stays, even if the layout does not offer it.
- New tables and blank files get the same five default fields as FileMaker, and a duplicated record gets its own primary key.
- Field options: turning global storage on or off warns first. The field's values are then erased when you confirm Manage Database, and kept if you cancel.
- Relationships graph: a link that would make a second path between two tables now offers to add another table occurrence.
- Field options: a validation message made by a calculation stays a calculation, and lookups can keep the current value or use a constant.
- Specify Calculation: a wrong formula is reported at once and your text is kept. The field list and long formulas scroll.
- Custom functions are shown and typed in the language of the interface, and checked when you press OK.
- Summary fields: the dialog shows the options that fit the operation (running, weighted, subtotaled, by population).
- Number boxes can be emptied and typed in again.
- Manage Security: the list of accounts scrolls.
- Manage External Data Sources: nothing is saved until you click OK, and Cancel undoes everything. You can add a file with "Add File…" and give several paths, one per line. Long lists scroll.
- Manage Value Lists: when OK is refused, nothing is half saved, and you can correct it and try again. Value lists can be copied and pasted.
- Value lists with two fields show every second value, sorted by the right field.
- "Edit…" in a drop-down list keeps the empty lines of the value list.
- A file used through a data source can no longer be changed or renamed by another program while it is in use. On a Mac and on Linux, this stops only programs that check for such a lock.
- A file used through a data source and left open by a crash is checked before use. A damaged one is not opened, and a message says so.
- A saved find is no longer lost when you close the file without changing anything else.
- Edit Saved Finds: Cancel undoes everything done in the window, and long lists scroll.
- Each account has its own saved finds, as in FileMaker. Those saved with BaseCraft 0.1.6 or older are given to every account.
- FileMaker shows every object of a layout part with more than about 250 of them after BaseCraft has saved it. A layout saved by an older version is right again once you add or delete an object in that part. Thank you to [@rhaksw](https://github.com/rhaksw) (#199).
- A layout text of more than 1,000 characters whose paragraphs are aligned in different ways is no longer cut.
- Long script trigger parameters, long conditional formatting values and large numbers of layout guides (77 or more) are stored the way FileMaker stores them. Thank you to [@rhaksw](https://github.com/rhaksw) for finding these (#199).
- A long formula that limits a privilege set to some records is read whole. Before, access to those records was refused, and the formula was lost when you changed the security settings.
- A text with many style changes (from about 118) keeps its styles between FileMaker and BaseCraft. Before, the field could look empty in BaseCraft, FileMaker could lose the styles, and a file with a very large number of changes could not be saved. Thank you to [@rhaksw](https://github.com/rhaksw) (#200).
- FileMaker shows and runs the finds you save in BaseCraft; before, they were empty there. In a file from an older version, the next find you perform or save corrects the others.
- Finds understand the "…" sign that the operators menu inserts, and English day names.
- Snapshot links work for files on a network share and keep the sort options. A file that is not on the disk no longer gives a broken link.
- Table View: a field from a second occurrence of the same table shows the related record, and can no longer be edited as if it belonged to the current one. Column totals are exact.
- Sort dialog: related summary fields are greyed, and related sort fields always show their name.
- Go to Record: typing a letter no longer empties the number.
- Send Mail: "Collect addresses…" can be checked before a field is chosen.
- Reports grouped by a related field show their group headings and subtotals in List view, Preview, print and PDF.
- GetSummary and exported subtotals follow every sort field, related ones included.
- The Sort dialog lists the related tables, and opens on the order a script gave.
- Snapshot links keep the direction of a script's sort, and open sorted by the right related field.
- Execute FileMaker Data API: running totals and subtotals follow the sort of the request.
- Older files: the script and layout that open with the file are no longer ignored. Thank you to [@GuenterBorg](https://github.com/GuenterBorg).
- A file renamed, moved or deleted while it is open: BaseCraft says so and asks for a name at the next save, instead of writing a new file at the old place. Thank you to [@rhaksw](https://github.com/rhaksw) (#154).
- On a Mac and on Linux, a file renamed in its folder while it is open is saved under its new name, as FileMaker does. BaseCraft shows the old name until the file is closed. Thank you to [@rhaksw](https://github.com/rhaksw) (#159).
- BaseCraft no longer replaces a file that another program, such as FileMaker, has open: it says so and keeps the changes as unsaved. This concerned encrypted files and files saved whole. Thank you to [@rhaksw](https://github.com/rhaksw) (#160).
- A file that another program has open is not opened, and a read-only file refuses what is typed, each with a message, as in FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#160).
- On a Mac and on Linux, a file moved to another folder while it is open is saved where it is now, as FileMaker does. New container files kept outside go beside it; FileMaker leaves them in the old folder, where they are not found again. A file put in the Trash is not followed. Thank you to [@rhaksw](https://github.com/rhaksw) (#161).
- Save a Copy As and a script's saved files no longer replace a file that is open in another program, and a file renamed while it is open is not opened a second time. Thank you to [@rhaksw](https://github.com/rhaksw) (#163).
- In a read-only file, New Record, Duplicate Record and the Delete commands are greyed, as in FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#162).
- Related records are deleted after the record's saved values, not after those still being typed, and a record that was never saved deletes none. Delete Record in an active portal row deletes that row's record.
- Auto-enter calculations follow changes made to a relationship's match field, to another calculation they read, or to a serial number given on commit.
- A calculation that reads a related field through Lookup, LookupNext, GetNthRecord or a custom function can be stored, as in FileMaker. Its result then stays until a field that its formula names, or the relationship's match field, is set.
- A calculation that is not evaluated when all its fields are empty follows FileMaker's rule: what counts is the fields it read. `If ( Name = "" ; "none" ; City )` is empty while Name is, and a formula that uses IsEmpty or GetAsBoolean always gives its result.
- Go to Layout enters a layout whose table occurrence was deleted from the relationships graph, which shows no records. Before, the script stayed on the layout it was on, and its next steps, such as Delete All Records, changed that layout's records.
- Replace Field Contents and Replace All no longer put in a value outside the range of a field whose validation is always done and can't be overridden.
- Importing with Update matching records or Add: a value that its field's validation refuses is left out, and the rest of the row is imported, as in FileMaker. Before, the whole row was refused. A row without a required value, or a new one with a unique value already there, is still refused.
- Importing with Update matching records: a row without a value goes to the records whose number match field is empty, the match field itself is written only with "Add remaining data as new records", and repetitions that the source does not give stay.
- The script step Import Records with Replace, into another table than the layout's, gives error 409. Before, it replaced the first records of that table.
- Replace Field Contents leaves the records that are open in another window, and says so.
- Changing a text field's type to Date or Timestamp writes its dates with their whole year, as the message says. Before, `3/4` stayed as it was and became another day the next year.
- A file changed in BaseCraft opens on the layout it was left on, with the same records found and the same current one, in FileMaker too. Thank you to [@rhaksw](https://github.com/rhaksw) (#186). Sorted records stay sorted, after a script's sort too (#187).
- A stored calculation that uses Self, such as `Total + Self`, reads its own last result. Before, it gave `?`.
- Changing a field's type evaluates at once the stored calculations that read it.
- After a custom function is deleted, only the part of a formula that calls it gives `?`; the rest still counts.
- Create Data File on a file that is open gives error 300. Before, it emptied the file.
- Execute FileMaker Data API: creating a record with `portalData` also creates its related records. Before, they were left out without a word.
- The Cut, Copy, Paste and Clear steps take a container's file as a whole: it can be moved or copied to another container. Before, Cut and Paste were refused.
- Calculation fields: « Do not evaluate if all referenced fields are empty » was read and written the wrong way round. In a file made by FileMaker, such a calculation gave a result where FileMaker leaves it empty, and the other way round. **Calculation fields made or changed with BaseCraft 0.1.6 or earlier have this option reversed: please check it in Manage Database.**
- **Records with an id above 2,113,663 are shown, found and saved.** Before, they were missing in large or often imported tables, and new ones were written in a form that FileMaker can't read. In a file written by BaseCraft 0.1.6 or earlier, such a record is read, and gets the right form once it is changed. Thank you to [@GuenterBorg](https://github.com/GuenterBorg).
- Merge fields with a repetition, such as `<<Phone[2]>>`, show that repetition on the screen, on paper and in PDF files. Before, they showed an internal code (Günter Borg).
- Custom menus made by older versions of FileMaker are read, sub-menus included. Save a Copy as XML works with these menus and with scripts of such files, and no longer writes characters that XML can't hold (Günter Borg).
- Printed texts: a tab leads to the next stop, every half inch; spaces typed at the end of a line keep a label away from its field; every width of condensed and extended text is followed; and a text with merge fields wraps at its own width, on the screen too. Thank you to [@rhaksw](https://github.com/rhaksw) (#189, #190, #191, #192).
- Lines break where FileMaker breaks them: after hyphens, commas and periods too, and no longer inside a word such as Mary-Jane. Texts with styles and the labels of buttons follow too. Thank you to [@rhaksw](https://github.com/rhaksw) (#193, #196).
- On the screen, a tab leads to the next half inch, as in FileMaker and on paper, also while you type in a field. Thank you to [@rhaksw](https://github.com/rhaksw) (#197, #201).
- On the screen too, spaces typed at the end of a line keep a centered or right-aligned label away from its field. Thank you to [@rhaksw](https://github.com/rhaksw) (#198).
- On a Mac, the lines under and through a printed text, and the color behind it, stand where FileMaker prints them. Thank you to [@rhaksw](https://github.com/rhaksw) (#194).
- Sorted texts stand in the order that FileMaker gives them: letters with accents, tabs and line breaks, and texts longer than a hundred letters. Groups, subtotals, GetSummary and SortValues follow the same order. Thank you to [@rhaksw](https://github.com/rhaksw) (#188).
- A pop-up menu whose list has the same value twice, with two values of the second field, is checked on the row that the field shows.
- The Sort Records step follows the two boxes of its sort order: records kept in sorted order, and empty values last. Before, it ignored both.
- Transactions: a Commit Transaction step in a sub-script no longer commits the transaction of the script that called it. Leaving a loop from inside a transaction reverts it at once. When the record being edited can't be committed, Open Transaction skips its whole block. Commit Transaction checks and commits the record still open in the window where the transaction began, even when another window is in front.
- Checking a box of a checkbox set adds its value after the others, and unchecking it removes one line. The other lines of the field keep their order, duplicates included.
- Relookup Field Contents leaves the records that are open in another window, and says so. A record committed in another window during a transaction stays when the transaction is reverted.
- Replace All goes from the insertion point to the last or the first record, by the direction chosen, and All changes everything. The texts of the script step Perform Find/Replace can be edited, and they are kept when the step is copied and pasted.
- Save Records as PDF can add its pages to an existing file, by script too, and the script editor has the option.
- After `==`, `*` and `@` in a text field stand for themselves, so an exact mail address can be found. Thank you to [@rhaksw](https://github.com/rhaksw) (#164).
- Ranges in braces, such as `{2019...2021}`, can be used in date and time finds. Thank you to [@rhaksw](https://github.com/rhaksw) (#165).
- A text is sorted by its first word: what stands before it, such as a bracket or a dash, no longer counts. Values without any word stand with the empty ones, and values that are no date or number come last. Subtotals, GetSummary and sorts by a value list follow the same rules. Thank you to [@rhaksw](https://github.com/rhaksw) (#166).
- Signs in quotes, such as `"@"`, find the texts that contain them. A `?` beside a word gives an error, and `=` also finds fields that only look empty. Thank you to [@rhaksw](https://github.com/rhaksw) (#168).
- On a Mac, pages are printed with the margins stored in the file, or with the usual ones of the paper, as in FileMaker. Long lists break at the same rows. Thank you to [@rhaksw](https://github.com/rhaksw) (#167).
- Layouts that began before FileMaker Pro 12 show and print their lines, fills and text positions as in FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#169).
- Where a layout still has a field or table that was deleted, `<Field Missing>` or `<Table Missing>` stands in its place, on screen and on paper, as in FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#170).
- Deleting a record or a table, or emptying a container, also deletes the files they keep outside the database, as FileMaker does. This cannot be undone. A file stays while another record uses it, or when somebody changed it since.
- In Layout mode, double-clicking a popover button shows its popover and opens its setup, and only one popover is shown at a time, as in FileMaker.
- Large files with charts open much faster and take much less memory, and a clone is saved without reading the records first. Thank you to [@GuenterBorg](https://github.com/GuenterBorg) for finding both (#2).
- Functions: a variable that is given an error holds `?` and the error, instead of keeping its old value. If and Case take the text `?` as true.
- TextEncode and TextDecode have all the characters of Shift_JIS, Big5, EUC-KR and GB18030.
- JSONValueExists and JSONValueCount find decimals and large whole numbers.
- Dates and times made from very small or very large numbers are right, or give an error when out of range. Texts used as numbers in them follow the usual rules (`"1e1"` is 10).
- Comparisons and relationships ignore the accents of all Latin, Greek and Cyrillic letters.
- Date separators and AM/PM marks follow the file's formats, and the system date and time formats follow the computer.
- ExecuteSQL reports syntax errors at their clause, uses the application's language for DAYNAME and MONTHNAME, and refuses LENGTH of a number field.
- `Get ( HighContrastState )` reads the Windows setting, and network addresses are read again after a few seconds.
- FieldDisplayNames is empty when a field has none, Lookup refuses the formula's own table occurrence, and Substitute puts `?` in the text for an argument in error.
- A printed Table View looks as in FileMaker: each cell has its field's font, style and colors, and long texts go onto more lines. Thank you to [@rhaksw](https://github.com/rhaksw) (#171).
- A printed Table View shows numbers, dates and times in their fields' formats. Thank you to [@rhaksw](https://github.com/rhaksw) (#174).
- A file is locked as soon as it is opened, so FileMaker can't open it at the same time. Thank you to [@rhaksw](https://github.com/rhaksw) (#172).
- A number too wide for its field prints as `?`, not as its first digits. Thank you to [@rhaksw](https://github.com/rhaksw) (#175).
- A long number in General format is shortened as in FileMaker: at most nine digits, or an exponent (`1.2346E+09`). Clicked into, the field shows it whole. Thank you to [@rhaksw](https://github.com/rhaksw) (#176).
- A long record goes on to the next page at the same line as in FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#177).
- In a printed Table View, each text stands at the top, middle or bottom of its row as the file's own table says. Thank you to [@rhaksw](https://github.com/rhaksw) (#178).
- A merge field whose style changes inside its placeholder shows in the style it begins with. Thank you to [@rhaksw](https://github.com/rhaksw) (#179).
- Table View on the screen shows numbers, dates and times in their fields' formats, and `?` for a number wider than its column. Thank you to [@rhaksw](https://github.com/rhaksw) (#180).
- Table View on the screen shows each field with its own font, colors and alignment, and wraps long texts. On a Mac the whole table looks as in FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#181).
- A form on the screen shows `?` for a number that doesn't fit its field, as on paper. Thank you to [@rhaksw](https://github.com/rhaksw) (#182).
- The file keeps the view you choose for a layout: Form, List or Table. Thank you to [@rhaksw](https://github.com/rhaksw) (#185).
- In Table View, the cell you type in opens downwards and shows all its lines, and a pasted text keeps its line breaks. Thank you to [@rhaksw](https://github.com/rhaksw) (#183).
- Table View shows the columns of fields that only a text of the layout merges, when the file has them. Thank you to [@rhaksw](https://github.com/rhaksw) (#184).
- A relationship between a text and a number: a text finds the number it reads as, so `007` finds 7. A number finds the text written the same way: 1,50 finds `1,50`, not `1,5`.
- Relationships with ≠, <, ≤, > or ≥ take the records whose match field is empty: an empty value is below every other. An empty field in the record you start from still finds nothing.
- In a portal's empty last row, a value typed into the match field no longer moves the new record to another one: it keeps the value of the record it belongs to, as in FileMaker. Set Field does the same.
- A portal's row stays in place while you type into its match field, and moves once you leave it.
- An auto-enter calculation that reads its own field, such as `Trim ( Self )`, is applied to what you type when it may replace the value.
- On Windows, lines of text are as far apart as in FileMaker, on the screen and on paper. So are the rows of checkbox and radio button sets.
- On Windows, Table View makes its headings and rows as high as FileMaker does for the fields' fonts.
- In Find mode, a layout text leaves out its merge fields, and keeps its variables.
- Keystroke triggers get FileMaker's code for the Insert key (5).
- A value list of related values with no starting table chosen can be saved, and gives no values, as in FileMaker.
- Sorting by a related field: records with no related record come last in ascending order and first in descending order, as in FileMaker.
- Sorting a text of several lines: a return comes before a space, and `a return b` is no longer the same group as `ab`.
- In an open popover, Tab goes round the popover's own fields, and Escape closes the popover.
- A file that is read-only on disk: global fields can be typed in, imports, Replace and the Script Workspace are greyed, Table View has no row to add a record, and script steps that change records give error 6.
- Finds made by scripts are no longer added to Recent Finds.
- A date find takes English day names in three letters (`mon`).
- Manage Database: the Options column names every validation check.
- Manage Database: a table can have a comment. A click on the Name or Type heading sorts the fields, and a second click reverses the order. The Options column names the storage first, then required and unique values.
- Manage Database: a relationship of a table with itself adds a second occurrence, as in FileMaker, in the same colour. Coloured tables in the graph have FileMaker's shade.
- Manage External Data Sources asks before Cancel drops your changes.
- A value list of related values can be saved before its starting table is chosen, as in FileMaker. Unrelated tables are greyed.
- Layout mode: Format > Text Color changes the state shown in the Inspector, and tabs of a fixed width are as wide as in FileMaker.

## [0.1.6] - 2026-12-31

This version is dedicated to [@rhaksw](https://github.com/rhaksw): most of what is new on a Mac and on paper is their work. Thank you.

### Added

- On a Mac, an iPhone's photos (HEIC) and TIFF pictures show in containers, and then on every system. Thank you to [@rhaksw](https://github.com/rhaksw) (#118).
- Manage Custom Menus: a menu item can be duplicated, and + in Select a Menu creates a menu.
- Export: the fields of the table and of every related table. Import: choose each auto-enter option, and another delimiter.
- Database Design Report: file options, script triggers, themes, menu sets and data sources.
- About BaseCraft shows the logo and the main contributors, and Release Notes opens the list of versions.
- On a Mac, printing uses the Mac's own print dialog. Thank you to [@rhaksw](https://github.com/rhaksw) (#95).
- On a Mac, a field takes emoji from the Mac's picker, and dictated words. Thank you to [@rhaksw](https://github.com/rhaksw) (#115).
- The main window opens with its last size and place. Thank you to [@rhaksw](https://github.com/rhaksw) (#116).

### Changed

- Text exports use the Windows character set by default, as in FileMaker. A message says when some characters cannot be written.
- `basecraft-cli print-pdf` prints on the file's own paper, or on the usual paper of your region.

### Fixed

- A file saved by BaseCraft ends as FileMaker's do. Before, FileMaker could store what it added to such a file in the wrong place, and the file could then no longer be read. **Before you change such a file in FileMaker, save it once with this version:** change anything in it here. A file that FileMaker has already changed isn't repaired. Thank you to [@GuenterBorg](https://github.com/GuenterBorg) (#2).
- FileMaker opens a file again after a script was renamed in BaseCraft. For a file that FileMaker refuses since then, rename any of its scripts once more with this version. Beside a script that runs with full access privileges, renaming is refused, as adding one is. Thank you to [@GuenterBorg](https://github.com/GuenterBorg) (#2).
- A field with several lines keeps its lines while it is edited: a click goes to its line, and Up and Down move between lines. Thank you to [@rhaksw](https://github.com/rhaksw) (#132).
- On screen too, pop-up menus, checkbox sets and radio button sets show what their value lists show, and drop-down lists show the value itself. Thank you to [@rhaksw](https://github.com/rhaksw) (#134).
- A value list that shows only its second field follows its own sort setting. Thank you to [@rhaksw](https://github.com/rhaksw) (#133).
- Execute FileMaker Data API checks the whole request before it writes: a record changed since it was read is no longer overwritten, and invalid values or dates are refused.
- Insert from URL keeps the backslashes in cURL options, and sends files that a container stores by reference.
- Add-ons: a relationship is installed with all its criteria or not at all, and BaseCraft lists what was left out.
- Script steps copied and pasted as XML keep the field's repetition, and Go to Layout pasted from FileMaker goes to the right layout.
- Save a Copy as XML writes the options of most script steps in FileMaker's form, and names the steps that are incomplete.
- Charts follow the found set, its sort and its groups. Scatter charts use their own X values.
- Printed headers, footers and grand summaries show the final total. Printing the current record prints it alone, with the totals of all the records.
- Merged fields, variables and symbols print in the text's own number, date and time formats.
- A tab control, slide control or group with "Hide when printing" prints nothing of what it holds, and groups in a portal's rows print. Thank you to [@rhaksw](https://github.com/rhaksw) (#127, #128).
- Pop-up menus, checkbox sets and radio button sets print what their lists show, and drop-down lists print the value itself. Thank you to [@rhaksw](https://github.com/rhaksw) (#129, #130).
- An object that names no font shows and prints in the first font of the file's list, where it is installed. Thank you to [@rhaksw](https://github.com/rhaksw) (#131).
- When a title page leaves no room, the first record prints on page 2, not over the title page. Thank you to [@rhaksw](https://github.com/rhaksw) (#122).
- Page breaks before and after a part work for every kind of part, and a page that a part starts itself is page 1 when the part restarts the numbers. Thank you to [@rhaksw](https://github.com/rhaksw) (#123, #124).
- In a layout printed in columns down first, summaries stay in the columns with their records. Thank you to [@rhaksw](https://github.com/rhaksw) (#125).
- A group's heading prints on the same page as its first record. Thank you to [@rhaksw](https://github.com/rhaksw) (#126).
- While a script is paused, buttons, scripts from the menu and triggers now run, and the paused script then waits again as before.
- Commands that must wait for the end of a paused script are greyed in the menus, the toolbar and the shortcuts.
- A script now waits while the window of a spelling step is open, and corrections always go to the record that was checked.
- With limited menus, moving from record to record stays possible.
- List view shows sub-summaries placed after each group.
- Each window has its own open popover; changing view shows the default tab panels again.
- A web viewer shows a separate page for each record, and pages written in a `data:` address appear exactly as typed.
- Merged fields and variables follow the formats of their text on screen; dates in variables are no longer shown month first.
- Tab no longer stays stuck in a repeating field.
- OnWindowTransaction receives its whole parameter, however many records changed.
- On a Mac, lines of text are as far apart as in FileMaker, on the screen and on paper. Thank you to [@rhaksw](https://github.com/rhaksw) (#120).
- Relationships: values that are not valid numbers or dates are no longer related to each other, ≠ works with several lines, and text is compared in the field's index language.
- Finds: Japanese, Chinese and mixed texts are cut into words as FileMaker does, emoji can be found, and a comparison sign without a value is refused instead of finding almost every record.
- Finds: `==` and quotes find texts that contain `..` or `>`.
- Summaries: averages of dates and times are shown as dates and times. On screen, headers, footers and grand summaries show the value for the whole found set.
- Field validation formulas can use related fields from the right table occurrence.
- Formulas: IsValid gives 0 without a related record, a field in error no longer spoils a total, and names written `${...}` are kept.
- JSON numbers with decimals compare as numbers, and JSONSetElement can start an array from an empty text.
- ExecuteSQL knows ROWID and ROWMODID, and follows the rules for empty values with NOT IN and NOT LIKE.
- Long dates show the year on German computers, and no longer repeat it on Japanese ones.
- Recover rebuilds a file whose first index page was wiped.
- Container files stored under a second base folder are found.
- Fields with FileMaker's Classic theme, as in converted files, no longer lose half of their text. Thank you to [@rhaksw](https://github.com/rhaksw) (#119).
- Delete All Records does nothing in Find mode or when no record is found.
- Rename File never replaces a file that already has the new name.
- Set Field without a formula leaves the field as it is.
- Export Field Contents no longer writes a file for an empty container.
- When a script closes another window whose layout has unsaved changes, BaseCraft asks whether to save them.
- Import Records reports refused rows, and a source longer or shorter than the found set. Replace keeps the whole found set.
- The column names of a DBF file are no longer imported as a record.
- Exports to DBF, HTML and FileMaker files have a row for each related record.
- Grouped exports follow the sort order and can include subtotals.
- Go to Object and Go to Field show the tab or slide panel they go to.
- Go to List of Records accepts ranges, JSON lists, a layout by name or number, and a new window.
- Variables work anywhere in a file path.
- A value list made from a field shows each line of its values as a separate choice.
- Copy Record no longer hangs on fields whose repetitions are side by side.
- What BaseCraft doesn't understand in a script step is kept when another step is changed.
- New script steps have FileMaker's default values, and long formulas are stored as FileMaker does.
- Many more script steps have an editor, and the repetition of Set Field, Go to Field and Go to Object can be typed.
- Formulas in scripts can call the file's custom functions and show their names.
- Go to Field goes to the repetition its formula gives.
- Else If and Go to Record keep pointing to the right place when steps are added or moved.
- Run or Debug with unsaved changes asks first.
- An options dialog stays open and shows the error while a formula doesn't compile.
- A data file step without its file or file ID is no longer saved: FileMaker may quit when it reads it.
- Scripts with three or more stored find requests are pasted correctly.
- The debugger's lists scroll and follow the current step.
- Custom menus: changes reach the file only when Manage Custom Menus is closed with OK. Cancel leaves the menus as they were, even if a script saves the file meanwhile.
- Custom menus: with several files open, the dialog changes only its own file.
- Install Menu Set and Tools > Custom Menus change the current window only, until it goes to another layout.
- Custom menus: a shortcut can be set on the desktop, and cleared.
- Custom menus: an item can be detached from its command, and a copied sub-menu stays a sub-menu.
- Custom menus: the same menu set can be duplicated more than once.
- Custom menus: when a change is refused, a message says why.
- Objects with « Sliding left » move in Preview, printing and PDF as in FileMaker: after an empty field, the space before it closes too. Thank you to [@rhaksw](https://github.com/rhaksw) (#96).
- A field shows its last line, cut at the end of the text box, when it fits only partly. Thank you to [@rhaksw](https://github.com/rhaksw) (#97).
- On a Mac, a window that comes back from the Dock works again. Thank you to [@rhaksw](https://github.com/rhaksw) (#100).
- On a Mac, a dialog no longer hides behind the window that waits for it. Thank you to [@rhaksw](https://github.com/rhaksw) (#101).
- In the Script Workspace, Backspace removes a step or a script, as Delete does. Thank you to [@rhaksw](https://github.com/rhaksw) (#102).
- On a Mac, Control-click opens the shortcut menu. Thank you to [@rhaksw](https://github.com/rhaksw) (#103).
- On a Mac, ⌘+ and ⌘- zoom the layout, not the menus and dialogs, and ⌘, ⌘M and ⌥⌘M work. Thank you to [@rhaksw](https://github.com/rhaksw) (#104).
- On a Mac, a file dragged from the Finder goes into the container it is dropped on. Thank you to [@rhaksw](https://github.com/rhaksw) (#105).
- On a Mac, scripts can save to the Documents folder: a full path may start with the disk's name. Thank you to [@rhaksw](https://github.com/rhaksw) (#106).
- On a Mac, Insert > Picture in Layout mode starts in the folder used last. Thank you to [@rhaksw](https://github.com/rhaksw) (#107).
- On a Mac, menus and dialogs use Helvetica Neue, easier to read. Thank you to [@rhaksw](https://github.com/rhaksw) (#108).
- Keystroke triggers: the up arrow gives code 29 and the right arrow 30, as in FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#113).
- On a Mac, the keypad's Enter saves the record, and "Go to next object using: Enter" works. Thank you to [@rhaksw](https://github.com/rhaksw) (#114).
- Layout mode: popovers are closed, and a double-click on their button opens one. They no longer cover the layout. Thank you to [@GuenterBorg](https://github.com/GuenterBorg) (#2).
- Replace Field Contents refuses an empty or wrong formula and changes nothing. Replace in Find/Replace acts only on the match still on screen.
- Imported text files keep their accents when saved by Windows, also in Convert, in folder imports and with `basecraft-cli import`.
- Excel import: text made of digits stays text in text and date fields. `.xlsm` files are read.
- XML import keeps the spaces after a comment. XML exports follow the step's format and the file's date order.
- Exported totals follow the sort of the found set.
- The Import Records step opens the folder it stores.
- ODBC import steps work with calculated account names and keep their options.
- A portal set not to delete its rows no longer deletes them.
- The Launch Center scrolls to the last template.
- Database Design Report: files with an apostrophe, # or % in their name open; merge fields are shown by name; scripts are listed only for the fields they use; every open file is listed.
- `basecraft-cli`: an export or a PDF that fails leaves the old file in place.

## [0.1.5] - 2026-12-31

### Added

- On a Mac, the menus are in the menu bar at the top of the screen, custom menu sets too. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#47).
- On a Mac, the Finder opens `.fmp12` files in BaseCraft, with Open With or a drop on its icon in the Dock.
  Thank you to [@rhaksw](https://github.com/rhaksw) (#41).
- On a Mac, words are checked with the Mac's own spelling checker until a word list is chosen. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#70).

### Fixed

- **Deleting a record could delete every record of a table joined by a relationship without a match
  criterion.** Such a relationship now relates no record, and the deletion is refused with a message.
- Perform Script on a script of another file no longer runs this file's script with the same number. It
  gives error 104.
- Script steps refuse what they may not change, with FileMaker's error, where they overwrote it:
  - Replace Field Contents puts serial numbers only in text and number fields.
  - Set Field refuses a repetition the field does not have.
  - Truncate Table needs full access, and no open record in the table.
  - Insert Picture, File, PDF and Audio/Video need a container on the layout.
- Find/Replace: Replace All asks first in a script, and leaves containers, records in use elsewhere and
  fields that cannot be modified alone. "Current field" without an active field says so.
- Script steps that cut, clear, paste or join text no longer lose the file of a container.
- Global fields are read in calculations without a related record.
- A stored calculation that BaseCraft cannot work out keeps the file's result when the record is saved.
- Changing the sort order of a step keeps its other options.
- The JSON functions keep whole numbers of 19 and 20 digits.
- Script steps read and write paths with folders, such as `file:sub/list.csv`, as FileMaker does. They
  were read as no path at all. Names with accents and data sources with long folders are right too.
  Thank you to [@GuenterBorg](https://github.com/GuenterBorg).
- PDF, TIFF, WebP and animated GIF files inserted by FileMaker are exported and copied as themselves, no
  longer as their preview. PDFs and rotated photos kept outside the file are read.
- Saving or copying a file to another folder says which outside container files were left behind.
- A file from an older format (.fp7, or an early .fmp12) or from a later version of FileMaker is refused
  with a clear message. BaseCraft opened it as a current file and rewrote it.
- Styled text with tab stops is read, and keeps its styles and tab stops when the record is saved.
- Record sets are cut where FileMaker cuts them; with some record numbers, FileMaker could miss records
  or find too few.
- Changing one option of a field no longer changes its other formulas and references.
- A new portal row stays visible until it is committed, even if the portal's filter excludes it.
- A field hidden by what is typed in it stays visible until you leave it.
- OnTimer scripts wait while a layout is changed in Layout mode; they saved unfinished changes.
- The New File script step no longer replaces the open file.
- Two windows no longer overwrite each other's changes to the same layout.
- Changing one data format of several fields at once keeps their other settings.
- The time separator of a field is stored where FileMaker reads it.
- Without a main dictionary, words are no longer all underlined as misspelled. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#52).
- Ctrl+P (Command-P on a Mac) opens Print. Thank you to [@rhaksw](https://github.com/rhaksw) (#53).
- In Layout mode, a selection box takes every object it touches, and with Ctrl (Command on a Mac) only
  those it encloses. Thank you to [@rhaksw](https://github.com/rhaksw) (#54).
- In Layout mode, a new part has its theme's color at once. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#55).
- In Layout mode, File › Close closes the file. Thank you to [@rhaksw](https://github.com/rhaksw) (#67).
- Revert Layout asks whether to discard the changes; it asked to save them. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#68).
- In Layout mode, Shift keeps a drag straight, and on a Mac, Command drags without snapping. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#69).
- Table View keeps the order, the widths and the hidden columns in the file, and a column is moved by dragging
  its heading. Thank you to [@rhaksw](https://github.com/rhaksw) (#71).
- The Inspector's position and size boxes work on all the objects selected. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#74).
- In Layout mode, the shortcuts of the View, Layouts and Arrange menus work. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#73).
- Renaming a field renames its labels on every layout, and deleting one removes its boxes and labels. Thank
  you to [@rhaksw](https://github.com/rhaksw) (#83).
- Table View takes its columns from the layout's body, from top to bottom. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#84).
- Scripts read calculated numbers correctly in files with a decimal comma.
- Set Field, Replace Field Contents and Insert Calculated Result keep the formatting of the result.
- Next Field and Previous Field follow the tab order, and Enter Find Mode goes to the first field.
- Go to Related Record goes to the first record in the relationship's sort order.
- Scripts with unbalanced If, Loop or Transaction blocks are refused when saved, and the wrong step is shown.
- Show Custom Dialog gives the right button number when a button has no label.
- GetLayoutObjectAttribute gives the content as displayed, nested objects and the hidden state.
- PDF steps work with containers of related tables.
- Data sources whose file name contains a dot are found.
- Select Window respects "Current file only".
- Exit Application quits the application instead of closing the file.
- A window brought forward by a script keeps its tab panels and sort order.
- Import from a folder says how many files were skipped, and a custom transaction error shows its message.
- The Data API step sends numbers between -1 and 1 correctly.
- In Table View, the "Modify..." window shows, hides, moves and adds columns. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#76).
- **Close File, Close Window on the last window and Exit Application no longer lose unsaved changes.** Close
  File and Close Window leave the other files open.
- Closing a window that is behind asks about its unsaved layout changes.
- The close box of the first window closes only that window while another one is open; it quit BaseCraft.
  Thank you to [@rhaksw](https://github.com/rhaksw) for checking FileMaker (#57).
- Quitting or closing a file runs OnWindowClose for each window, then OnLastWindowClose. False keeps the file
  open.
- Two windows with the same name no longer mix their state, and New Window keeps the find request and tab
  panels of the window you leave.
- Open File and Close File on a data source work from any open file.
- The window size and position functions follow the real window. Move/Resize Window, New Window and Adjust
  Window place it by its outer size.
- OnRecordRevert runs after Revert Record and can no longer refuse it.
- Going back to Browse mode runs OnModeEnter, then OnRecordLoad.
- Failed finds, an import folder with no matching file and the PDF steps show their alert when error capture
  is off. Cancel stops the script without a second message.
- Save Records as PDF asks which records to save, how a blank record looks and the first page number.
- Export Field Contents always writes UTF-16. Open URL opens the address as you edited it.
- In Layout mode, a new text starts empty; it started with the word "Text". Thank you to
  [@rhaksw](https://github.com/rhaksw) (#75).
- In Layout mode, a text's box grows with its type. Thank you to [@rhaksw](https://github.com/rhaksw) (#72).
- Every shortcut shown in a menu runs its command, with exactly its keys, and does nothing where the command
  is grey. Keyboards with a French layout are covered.
- **Records of an open transaction are no longer written to the file while its script waits.** Closing or
  quitting then reverts the transaction and saves the rest, and Manage Database waits until it ends.
- A save that failed once, because the file was in use or the disk full, is tried again.
- Scripts and the user share the find requests, and Modify Last Find gives the last find performed.
- Object triggers run in Find mode.
- **A damaged page no longer makes records disappear without a word.** The file is not opened, and the
  message says to use Recover.
- A wrong link between two pages no longer hides records, layouts or scripts.
- Extra zeros at the end of a file no longer block changes to its tables, layouts and scripts.
- Saving no longer erases data that a crash left out of the file's index: Recover can still bring it back.
- Recover rebuilds every index, and removes one it cannot rebuild instead of leaving it empty. It is built
  again when needed.
- Recover can save the recovered file in another folder or under another name.
- Arabic, Indic and other composed characters are indexed as FileMaker does. A text made only of line ends
  is indexed as empty.
- Repeating number, date, time and timestamp fields keep their index entry when another field changes.
- On a busy Windows computer, a new file could get other date and number formats than the computer's.
- Long names, comments, values and messages, or in other scripts than Latin, are saved correctly in Manage
  Database, value lists and custom functions. Changing them leaves no old copy.
- Files with 128 relationships or more can be edited.
- OK in a field's options without a change keeps its index, its summary settings and its next serial number.
- Turning on a field's index in a table with records builds it. It did nothing.
- A calculation that uses a related, summary, global or unstored field is saved as unstored, and BaseCraft
  says so.
- A field whose calculation BaseCraft cannot read can be renamed, and keeps its calculation.
- Serial numbers start at 1 when the file holds no next value.
- New layouts have the default parts and copy nothing from other layouts. Duplicate Layout keeps the
  layout's settings.
- Two value lists can swap their names.
- Font and theme names in any script are read.
- Changes to tables, fields and layouts are signed with your user name and account.
- Command line: value lists of another file say whether their values were read.
- In Table View, "+" makes a field and a double-click on a heading renames one, and the file keeps new
  columns. Thank you to [@rhaksw](https://github.com/rhaksw) (#85).
- A field that leaves or enters a layout's body leaves or enters its Table View too, in the file as well.
  Thank you to [@rhaksw](https://github.com/rhaksw) (#86).
- New Layout/Report's Table makes a table and asks for its fields; it made an empty form. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#88).
- A text of several lines on a layout shows its last line, on screen, in print and PDF. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#89).
- A field in a trailing grand summary prints the last record's value. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#90).
- Layouts made with BaseCraft no longer open as an empty page in FileMaker. Files saved by earlier versions are repaired the next time they are saved. Thank you to [@rhaksw](https://github.com/rhaksw) for finding the cause (#62).
- Changing one option in Layout Setup no longer turns the other usual ones off in FileMaker.
- New layouts and reports take the file's default theme.
- Manage Themes no longer overwrites what changed in the file while it was open. Escape cancels it, and its list scrolls.
- An imported theme keeps its fonts.
- Save as New Style works with FileMaker's themes, keeps the whole look (hover and pressed too), and waits for Save Changes to Theme.
- Change Theme lists the file's own themes first. Rename Theme is greyed for a theme supplied with the application.
- Objects with « Sliding up » move up in Preview, printing and PDF, and « Also resize enclosing part » makes the record shorter. Thank you to [@rhaksw](https://github.com/rhaksw) (#91).
- Fields print without their own fill and border when « Delineate fields on current row only » is on, the usual setting, as in FileMaker. To print them, turn the option off in Layout Setup. Thank you to [@rhaksw](https://github.com/rhaksw) (#92).
- A field's text prints at the same place as on the screen. Thank you to [@rhaksw](https://github.com/rhaksw) (#93).
- Undo, inserting and typing in a global field no longer open or stamp the current record, in Table View too.
- Omit Multiple that empties a sorted found set leaves it unsorted.
- The Paste script step reads the system clipboard on Windows.
- The Data Viewer keeps its expressions when BaseCraft restarts, scrolls, and takes French function names.
- The Show/Hide Menubar step hides the menu bar.
- The lists of the fields that depend on a field are written where FileMaker reads them. For a field made
  with 0.1.4 or earlier, they are put right when its options are changed.
- References to fields and value lists numbered 128 or more, in relationships, lookups, summaries and
  validations, are written with their right length.
- Formulas that name a field or a custom function numbered 128 or more are read from FileMaker's files
  and written as FileMaker writes them. Thank you to [@GuenterBorg](https://github.com/GuenterBorg) (#2).
- The finds stored in script steps keep the numbers of their requests. Thank you to
  [@GuenterBorg](https://github.com/GuenterBorg) (#2).
- Labels print where FileMaker prints them: the column width kept in the layout, down first, heights at
  72 points per inch, the address centred. Layouts set to print in columns do so in Preview, Print and
  PDF. Thank you to [@rhaksw](https://github.com/rhaksw) for measuring them in FileMaker.
- Repeating fields print all the repetitions shown, in portal rows too.
- A blank record prints without global or calculated values, in plain boxes or underlines.
- `<<$$variable>>` prints its value, `<<` and an unknown merge field print as typed, and a field value
  that looks like a placeholder is left alone. A merge field naming an unknown table occurrence no
  longer shows a field of the current table.
- Preview breaks the pages where the PDF does. No record's body shares the page after a discarded
  remainder, and page numbers restart after a header or footer that asks for it.
- Text is printed on the lines where FileMaker puts it, and a line that begins above its label or its
  page is no longer lost.
- Conditional formatting: "is between" reads its second value by the field's type and the file's formats.
- Browse: a value with styled text wraps inside its field.
- Ungrouping objects, or dragging one out of a portal, panel or group and then deleting that container,
  no longer makes the save fail or deletes the objects taken out.
- Objects dragged into or out of portals, tab and slide panels and popovers are saved in the right
  container. Grouping keeps the tab order, and moving a portal updates it.
- The default front tab, the order of the panels, the number of repetitions shown and centred objects
  are saved.
- Long formulas on layout objects are saved and read whole, and button labels and tab names of 128
  characters or more are stored correctly.
- A layout formula that BaseCraft cannot compile is no longer written wrongly: the file's own form is
  kept, or the save is refused with a message.
- Pasted into another file, a formula using a plug-in function that has to be renumbered becomes a
  comment, and the paste message says so.
- Every `{{symbol}}` on a layout is recognised, in the interface's language.
- Adding a container keeps the index entry of an external file that could not be read.
- **Closing BaseCraft while its window is minimized lost the text being typed in a record and the unsaved
  layout changes.** It now saves or asks, as the close box does. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#26).
- A file opens on the records that were last found, still sorted and on the same current record, as in
  FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#35).
- **On a Mac, Command-Q and the other ways of quitting lost what was not saved.** They now save or ask
  first. Thank you to [@rhaksw](https://github.com/rhaksw) (#34).
- In Table View, Find Mode stays a table, with a row for each find request. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#43).
- In Form View, New Record enters a container that is first in the tab order. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#45).
- On a Mac, the small remove buttons of the Script Workspace show a cross, not an empty box. Thank you
  to [@rhaksw](https://github.com/rhaksw) (#44), also for the calculation tests on a Mac (#42).
- In Table View, New Record puts the cursor in the first column that can be typed in; what was typed went
  nowhere. Thank you to [@rhaksw](https://github.com/rhaksw) (#38).
- In Table View, a field's checkboxes, radio buttons and drop-down calendar work in its column. Thank
  you to [@rhaksw](https://github.com/rhaksw) (#40).
- Table View shows the columns in the order and widths kept in the file, with its row and heading
  heights, on screen and on paper. Thank you to [@rhaksw](https://github.com/rhaksw) (#36).
- On a Mac, the menus show the Mac's own keys, and Control or Command with the up and down arrows work as
  in FileMaker. Thank you to [@rhaksw](https://github.com/rhaksw) (#31).
- In Table View, the column headings stay in place while the rows scroll. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#29).
- A file without a page setup prints on the usual paper of the computer's region: Letter in the US and
  13 other regions, A4 elsewhere. Thank you to [@rhaksw](https://github.com/rhaksw) (#32).
- Insert › Picture or File and Export Field Contents act on the container of the current record, not of
  the one you had left. Thank you to [@rhaksw](https://github.com/rhaksw) (#24).
- In Table View, drop-down lists and pop-up menus show their arrow only in the row being edited. Thank
  you to [@rhaksw](https://github.com/rhaksw) (#25).
- List View and Table View bring the current record back into sight when a window that showed no row
  shows some again. Thank you to [@rhaksw](https://github.com/rhaksw) (#22).
- Layout mode: a click on a tab brings its panel to the front, and so do the arrows of Slide Control
  Setup, so objects on every tab and slide can be seen, selected and edited. Layout mode opens on the
  tab shown in Browse mode. The default tab does not change.
- Layout mode: objects pasted, duplicated or inserted over a tab or slide control go into its front
  panel instead of showing on every tab.
- Going to another layout, or leaving Layout mode, shows the default tabs again; a tab control could
  come up empty.
- Saving a record is faster in a table with a word index that holds no words: only that index is
  built, not all of them. Thank you to [@rhaksw](https://github.com/rhaksw) (#20).
- In Table View, a field placed twice on the layout shows what the copy in front shows: bullets only
  if that one is concealed. Thank you to [@rhaksw](https://github.com/rhaksw) (#21).
- List View and Table View scroll to the record made current. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#19).
- Table View shows the pictures in container fields. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#18).
- An empty merge field alone on its line leaves no blank line, on screen and on paper. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#16).

## [0.1.4] - 2026-12-30

### Fixed

- **Saving a record you had edited could rewrite the result of its stored number, date and time
  calculations.** Several lines became one number, `01234` became `1234` and `12 kg` became `12`;
  dates and times lost the form they were written in. A result already altered is put right when a
  field the calculation reads is edited.
- **Saving erased the stored calculations that the logged-in account may not see, in the records it
  had edited.**
- A number calculation that is not stored keeps its text in fields, charts, exports and other
  calculations, and related number fields print and export with the text they hold.
- Replace All and Replace Field Contents keep text styles, and stored calculations follow the styles
  of the fields they copy. Replace Field Contents by calculation sees the found set and its order.
- Numbers, dates and times in fields are read in the file's own formats, and keep the separator or
  AM/PM form they were typed with. A typed date, time or timestamp that does not read is refused
  instead of stored; under a number, date or time format, a value that is not one shows nothing.
- Summaries of repeating fields count every repetition; List keeps numbers as entered.
- GetSummary, TableIDs, LayoutObjectNames, DatabaseNames and ExecuteSQL's table names answer as
  FileMaker does; Insert From Index shows one line per index key.
- Record ids are never given twice, and the modification count is saved.
- External container files go to the field's own folder, and a lost file can be put back by inserting
  it again. Quick Find no longer searches container file names.
- A field defined in Manage Database goes on the current layout with its label, as the two layout
  settings say. Thank you to [@rhaksw](https://github.com/rhaksw) (#15).
- In List View, the header and the footer stay in the window while the records scroll. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#17).
- Charts: in a file with a decimal comma, 3,5 was drawn as 35, and times and dates were drawn from the
  digits of their text. Charts now draw the values themselves (seconds for a time, days for a date),
  including the X values, radii and Y axis limits of Bubble and Scatter charts.
- Charts: a Bubble chart pasted from XML with more Y series than X or radius entries drew wrong
  positions and sizes.
- In Table View, a click on a cell opens the field's drop-down list or pop-up menu. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#14).
- A concealed field shows eight bullets, however long its text, on screen and on paper. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#13).
- **In Table View, typing in the cell of a picture or file removed it, without a message.**
  The cell now takes no typing and names the file. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#12).
- In Table View, a concealed field shows bullets instead of its text, for screen readers too.
  Thank you to [@rhaksw](https://github.com/rhaksw) (#11).
- The report assistant puts each total under the column it totals, as FileMaker does. Thank you to
  [@rhaksw](https://github.com/rhaksw) (#10).
- **A text with a style and a curly quote, a euro sign or another character outside
  the Latin alphabets, saved by FileMaker, showed as an empty field.**
- In Table View, Preview, Print and Save as PDF show the table, with its headings on
  every page, instead of the layout's form (#8, thanks to @rhaksw).

## [0.1.3] - 2026-12-30

### Added

- Layout mode: View › Show. Sample Data shows the current record's values, or
  made-up ones by type, instead of the field names; Text Boundaries, Field
  Boundaries and Quick Find badges. The settings last for the session. The other
  items are greyed for now.
- Layout mode: superscript, subscript, lowercase, title case and highlight on
  text objects, and every Format › Style item on part of a text. Styles are
  copied and pasted as XML. Format › Size › Other… takes whole numbers from 1 to
  500. Format › Line Spacing › Other… opens the Paragraph dialog (alignment;
  height in lines, points, inches or cm); heights in points are drawn and
  printed.
- Charts: Chart Setup › Styles offers FileMaker's 20 colour themes, and charts
  are drawn in the colours of their theme on screen, in Preview and in PDF.
  *Solid color* is not offered yet.
- Layout mode: the Format menu and the formatting bar act on the selected
  objects and on the text selected inside a text object (font, size, style,
  alignment, line spacing, colour).
- Layout mode: Dynamic Guides. While an object is moved or resized, blue lines
  show the edges and centres it lines up with, arrows show equal gaps, and it
  snaps to them within 6 points; a tooltip gives its position or size. View ›
  Dynamic Guides turns the lines and the snapping off.
- Inspector › Styles: Save Changes to Current Style moves an object's local
  formatting into its style, and Rename Style… renames a style. The layout
  shows both at once and keeps them when saved; Save Changes to Theme gives
  them to every layout using the theme, Revert Theme Changes drops them.
- Accessibility Inspector: an object's label, title and help can be set (typed
  text or a formula), are saved in the file, and follow the object when it is
  copied, pasted or duplicated. Screen readers get them in Browse and Find mode:
  the label's text, else the title, names the object, and the help describes it.
  Fields that cannot be typed in and the layout's texts are told too. Deleting a
  label and undoing it brings its link back, even after a save. Save a Copy as
  XML writes them.
- Popovers open where FileMaker Pro 26 opens them, in Browse and Find mode,
  form and list view: beside their button, on the side chosen in Popover Button
  Setup, which is now saved. Near the window's edges they slide, go to the
  other side or shrink; the mouse wheel scrolls the contents of a shrunk one.
- Objects follow their anchors (autosizing) when the window is larger than the
  layout, in Browse and Find mode; in List view across only. A portal anchored
  top and bottom shows more rows, its objects and a group's members go by their
  own anchors, and a button bar's segments share its width. Grouping objects
  gives the group its members' anchors; an anchor set on a group is set on its
  members.
- Shadows, gradients of any number of colours, borders with their own width,
  colour and line style on each side, and a portal's row, alternate row and
  active row looks are drawn on screen and in PDFs. Shadows are set in the
  Inspector (Appearance › Advanced Graphic): color, opacity, offsets, blur and
  spread. They blur as measured in FileMaker, start at 0, black and 100 %
  opacity, and take their last values back when ticked again before leaving
  Layout mode. Objects copied and pasted as XML keep their shadows.
- Drop-down lists work as in FileMaker, in Browse and Find mode and in portals:
  in the open list, typing moves the highlight; Return or a click takes the
  value and goes to the next field; Tab and Escape leave the value alone. With
  the list closed the field is an edit box, and « Auto-complete using value
  list » completes the typing. « Edit… » and a pop-up menu's « Other… » work in
  Find mode too.
- The Inspector sets the options of drop-down lists, pop-up menus and drop-down
  calendars: arrow or icon, auto-complete, other values, editing of the value
  list.
- Button bars can be vertical (Button Bar Setup), in every mode and in PDFs.
- A popover's title and contents are copied and pasted as FileMaker layout XML, as
  are button bars. In Layout mode a popover's × hides it and Format › Show
  Popover shows it again; text inserted after a click in a popover goes into it.
- Field Options: serial numbers generated on commit, « Value from last visited
  record » and « Strict data type » can be set; they were shown but did nothing.
- Replace Field Contents, Relookup, Delete All / Delete Found Records, Import
  Records and container fields work on a table of another file. That file is
  written once with the whole change, or nothing changes.
- Import Records brings the container files of another FileMaker file, also
  into a new table; files that file keeps outside itself are not read, and the
  summary names their fields. A script step's stored FileMaker source is read.
- Excel export: field names in the first row, worksheet name, title, subject
  and author; Save Records as Excel can save the current record only. The
  script steps run, edit and store these options.
- Edit Saved Finds: New… and Duplicate.
- Save a Copy as XML: a dialog to choose the open files and the catalogues;
  several files are saved beside each other with a summary.
- Insert from URL: `--form name=@$variable` sends a file, `<$variable` its
  text, with `;type=` and `;filename=`. Replies in windows-1252, ISO-8859-15
  and UTF-16 are read.
- Find requests stored in a script step can use variables.
- Script Debugger: Set Next Step, Set Breakpoint, Remove Breakpoints, Edit
  Script… and Disable Script Triggers.
- Insert › From Index… works in a find request.
- Check Consistency (File › Recover…, `basecraft-cli check` and the MCP tool
  `check_file`) reports the fault of version 0.1.0 and 0.1.1 that Claris's tool
  reports as error 805, and BaseCraft puts such a file right the next time it
  saves it.
- `GetTextFromPDF` returns the text of a PDF in a container field (« ? » for an
  encrypted or damaged file, empty for one that holds only pictures).
- Print Setup: the paper and orientation are saved in the file, where FileMaker
  keeps them, and are there again when it is reopened; the Print Setup step saves
  its own too. The printer settings FileMaker stored are left as they are. A
  read-only or hosted file, or an account without full access, keeps the choice
  until the file is closed.
- Print Setup: A6, B5 (JIS), Executive and Tabloid; a paper size stored by a
  Print or Print Setup step that is not in the list is used as it is.
- Manage Custom Menus: items, and the menus of a set, can be moved (by their
  handle or with Ctrl+Up / Ctrl+Down); Edit… works in the set editor; the
  Define… buttons open the calculation dialog.
- Custom menus: an item's action is a script step, chosen with its options, saved
  in the file and run from the menu bar or by its shortcut in Browse, Find and
  Preview mode. A step that names a field or a layout cannot be chosen yet; one
  stored by FileMaker that BaseCraft does not understand is greyed and kept.
- A field's context menu: find matching records, constrain, extend, sort by
  value list, size, style, colour and export work, also on calculation fields
  and in Table view. Copy Request, Snapshot Link and Send Mail work in the
  record's menu.
- Export Field Contents writes a text field to a file.
- Privilege set editor: manage accounts, database and custom menus, Open Quickly,
  idle disconnect, password expiry and access per value list.

### Changed

- **Security.** Container files kept outside the database's folder (another
  folder, a network share) are read and written only after you agree; in the
  command line, with `--container-folder`. A script cannot overwrite, delete or
  rename an open database (800). Script Debugger and Data Viewer need an account
  that may modify the scripts. « Allow exporting » also covers Copy All Records
  and Snapshot Link. A host address with a user name (`@`) is refused.
- **The Windows installer offers BaseCraft in « Open with » for .fmp12 files and
  no longer replaces the program that opens them.** If 0.1.2 or earlier took
  them over, choose FileMaker Pro again with Open with › Always.
- macOS: Finder no longer offers BaseCraft for .fmp12 files, because it opened
  without the file. Use File › Open… or drop the file on the window.
- View › Zoom scales the layout only, not the menus, toolbars and dialogs
  (Layout mode still zooms everything).
- `run-script` (command line, MCP): steps that need the application (Print, Save
  as PDF / Excel, Save a Copy as, Open URL, Send Mail…) give error 3 instead of
  0, and so does Insert from URL with `file:`. Set Error
  Logging is accepted without effect: BaseCraft writes no error log.
- `new-file` never replaces a file and `print-pdf` refuses the open database. In
  the MCP server, `password_env` must be named `BASECRAFT_FMS_…`. PDFs made for
  printing are removed from the temporary folder at a later print or start.
- Script breakpoints are set in the Script Workspace's margin only while the
  Script Debugger is open, and belong to the script's unsaved changes until it is
  saved. They stay on their step when steps are added, moved or deleted. Remove
  Breakpoints clears those of the paused script only. Breakpoints are saved in
  the file, with the script, as FileMaker stores them; setting or removing one
  from the debugger needs the right to edit scripts.
- Disable Script Triggers works only while the Script Debugger is open, and is off
  again once it closes; the menu item has no check mark. Closing the debugger lets
  a stopped script run to its end without stopping at breakpoints.
- ODBC import steps pasted with `FieldOptions="0"` import without auto-enter, as
  in FileMaker; 0.1.0 to 0.1.2 followed the `AutoEnter` attribute.
- Replace Field Contents, Relookup Field Contents and Revert Record/Request steps
  with « With dialog: On » show the same dialogs as the menu commands. Replace
  opens its whole dialog with the step's choice preselected, and the user can
  change it. Escape cancels (error 1). Records › Relookup Field Contents… names
  the match field and the number of records.
- `basecraft-cli schema delete … table` keeps the table's occurrences;
  `--with-occurrences` deletes them too.
- Large tables: typing in a field, typing next to a large portal and lookups
  are much faster. Opening a file and saving after each commit take about a
  third of the time (measured with 60,000 records).
- Deleting a record also deletes the related records of further files, however
  many files the relationships go through, each file under its own account. All or
  nothing: a missing file gives 110, a refused record 200, and nothing is deleted.
  A file that needs a login, or is protected, is asked about first (a script gets
  110).
- Delete All and Delete Found Records delete nothing (200) when a related record
  may not be deleted; before, the other records went.
- When writing one of several files fails, the open file included, those already
  written are put back and the deletion is refused.
- A deletion is refused (110) instead of leaving related records behind when a
  relationship depends on a file that is not open or not found.
- A second file open in its own window uses the account logged in there, not its
  automatic login.
- `basecraft-cli` refuses (110) a deletion that leads to another file.
- Replace Field Contents, Relookup Field Contents and Revert Record ask first
  when the step is « With dialog: On »; Cancel gives error 1.
- Save a Copy as, Save Records as PDF and Save Records as Excel accept
  variables and full paths, ask before writing outside the file's folder, and
  return an error when nothing was written.
- Save Records as Excel writes the layout's fields by position, related fields
  included (not those in portals). Excel exports give one row per related record.
- Fields and buttons take the theme's look for hover, pressed and in focus, not
  only their own overrides.
- Scripts give more of FileMaker's error codes: sorting by a field without
  access 204, inserting by reference a picture that is not one 735, exporting to
  an unknown file type or into a missing folder 800, replacing the contents of a
  calculation field 201, printing without the privilege 9, pasting an empty
  clipboard 3.
- **Custom menu shortcuts need Ctrl, and those saved by BaseCraft 0.1.2 or
  before must be set again**: their Ctrl, Shift and Alt keys were
  stored with other values.
- **« Available menu commands » (All, Editing only, Minimum) in privilege sets now
  takes effect.** Sets left on Minimum, the default of a new set, have most menus
  greyed: choose All under Other Privileges for the normal menus.
- « Allow user to override data validation warnings » takes effect too.
- Layout mode, Check Layout…: Replace corrects the word everywhere on the layout,
  keeping text styles, and objects are resized to fit their text. Merge fields
  and symbols are skipped, locked objects are left unchanged. A check can be
  undone in one step (FileMaker cannot undo it).
- Script steps that commit the record (New Record, Perform Find, Sort, Omit…) run
  OnRecordCommit first; steps that change the mode or the layout run OnModeExit
  and OnLayoutExit; the opening script, OnTimer scripts and triggered scripts run
  the triggers their steps cause; New Window and closing a window run the
  triggers of their layout.
- Send Mail asks before creating several emails.
- Layout mode: moving or resizing an object starts after 9 pixels, so a click no
  longer shifts it.
- Inspector › Styles: styles are in alphabetical order; Rename Style and Delete
  Style are greyed on the Default style.
- The XML copy names the file's default menu set and the menus' own conditions
  and modes. The Database Design Report gives the scripts' full access, the
  layouts' Quick Find and menu settings, and the default menu set and theme.

### Fixed

- **Data loss:** in a file from FileMaker, containers stored in the database and
  numbered 128 or higher in their table could be missing on screen and be removed
  at the first save. No container is removed any more while a record's reference
  is not understood. Do not save such a file again with 0.1.2 or earlier.
- In List view, a summary field in a sub-summary part shows its group's value, not
  the found set's (#4, thanks to @rhaksw).
- The report assistant's lists scroll to every field (#3, thanks to @rhaksw), and
  its subtotals and grand totals are in the finished report (#6, thanks to
  @rhaksw).
- In files whose formats are not French (US, UK, Swiss, year-first…), the indexes
  of number, date, time and timestamp fields were written as if the file were
  French, so FileMaker could miss records in finds and relationships. They now
  follow the file's formats, and the first save repairs those of older versions.
- In day-first files, a stored date without its year, or followed by a time, was
  read with day and month exchanged.
- Saving a database or a copy into a folder where another file has the name of a
  container's file no longer leaves that container out silently: nothing is saved
  and the file is named. After a Save As, new container files take their names from
  the new folder.
- Lowering a field's number of repetitions no longer drops the files of the hidden
  ones at the next save.
- **A date, time, timestamp or decimal number being typed was lost when a
  toolbar button was clicked, or the window closed, before leaving the field.**
  Every way of leaving a field now keeps it and runs its triggers. After a
  refused date, OK goes back to the field.
- **Files in global containers were lost at save, and files over about 16.5 MB
  stored in the database were cut when it was opened again.**
- An edit left open in a window behind could be mixed with a new record typed in
  the front window, or dropped when closing. Quitting or closing no longer drops
  the unsaved layout changes of a window behind. A deletion that would take a
  record being edited in another window is refused.
- Layout mode: undoing or redoing a move no longer removes objects when the move
  before was of another selection; Undo no longer takes back a name or hidden
  flag set in Manage Layouts.
- Manage Value Lists, Custom Functions, Custom Menus and pasting schema no
  longer lose layout changes not yet written to the file (web version, files
  that could not be written). Uninstalling an add-on while editing its layout no
  longer crashes.
- Renaming a field, table occurrence or custom function no longer re-evaluates
  the stored calculations that name it. A field whose definition names something
  deleted can be renamed and commented.
- A new script never takes the id of a deleted one, so an old button no longer
  runs it.
- Manage Database: OK no longer drops a calculation left for « Manage
  Relationships… »; Specify Table no longer takes away a table's only
  occurrence. Manage Custom Menus: Cancel and the close box discard the changes,
  after a question.
- A custom menu set also turns off the shortcuts and toolbar buttons of the
  commands it leaves out. The Data entry choice of File Options takes effect at
  once.
- Go to Portal Row [Next; Exit after last] leaves the loop, and a portal with a
  scroll bar is reached to its last row; before, adding a line could overwrite
  an existing one.
- Insert from URL sends its request once when its URL changes at each
  evaluation. Rename File outside the database's folder no longer asks again and
  again. A variable after a path prefix (`file:$path`) is replaced.
- A button's script run during a pause no longer reverts the paused script's
  transaction, and a move made during Pause/Resume Script no longer fires its
  triggers twice.
- Imports: 0.1 in an Excel file arrived as 0.10000000000000001; an import into
  another table updates its records instead of adding them all; a chosen
  delimiter handles blank lines and quotes as the default one does.
- Duplicate Record keeps the text styles. Values BaseCraft cannot read are kept
  when the record is edited. Export Field Contents of an outside file that was
  not read gives error 100 and writes nothing.
- Value lists taken from a date, time or decimal number field are in the file's
  formats; picking an item stores the right value. Times with fractions of a
  second read back in decimal-comma files; Excel export writes real dates for
  year-first and day-first 12-hour files.
- Formulas: names with a word starting with a digit (« Adresse 2 ») are
  accepted; `GetFieldName` names the table occurrence of an unqualified field; a
  container counts as 0 as a number; large powers of decimal numbers are
  calculated; ExecuteSQL DISTINCT, UNION and GROUP BY are faster. Errors are in
  the interface's language.
- A global field's validation looks at the global's value; its auto-enter
  options no longer write in records.
- Preview, printing and PDF show the second field of a value list for pop-up
  menus and drop-down lists, as Browse mode does. A text with several layout
  calculations and mixed styles shows each one's own value. A field that slides
  left is no longer cut by its padding. A web viewer's address, which could hold
  a key, is no longer printed.
- The PDF script steps, and appending to a PDF, refuse a protected or damaged
  PDF (error 830) instead of writing a file with lost pages.
- Hosted files: edits are no longer lost on Close, Quit, Refresh, a dropped
  connection or an expired session: they are sent again, or you are asked. You
  can log in again when the session expires. New records show the server's
  serials and calculations, layouts of one table share edits, and deletes and
  emptied containers reach the server. Fields the Data API does not write are
  read-only, and schema dialogs are refused. Opening a hosted file keeps the
  file already open.
- Web version: value lists, saving indexed number or date fields, and
  conditional formatting no longer stop the application; dates typed without a
  year take the current year. It carries the licences of its components.
- Save a Copy as XML no longer crashes on a damaged layout whose objects contain
  themselves. Recover rebuilds the indexes and clears the cached settings when
  only those boxes are ticked; the log said so but the file was unchanged.
- Windows: BaseCraft no longer opens a console window. If it stops by itself,
  the reason is in `crash.log` in its settings folder.
- A calculation that needs itself (for example through the relationship it is the
  match field of) no longer closes the application; it reads as empty. A very long
  chain of calculations is `?` on the records too deep only, and its memory is
  limited (512 MB).
- The English interface no longer shows French in Check Consistency, Recover, the
  standard menus of a custom menu set, Change Password and calculation errors. In
  English, Recover's default file name is `<name> Recovered.fmp12`, also in the
  command line and MCP.
- New files take the computer's regional formats (they were always French), and a
  clone those of the computer where it is first saved (it was read as US English).
  28 more regions are known on macOS and Linux; where the region is not known, a
  decimal point and a comma are both accepted, so 1.5 is never read as 15.
- Edit › Redo by menu after Edit › Undo; the dotted line and the name of fields in
  Layout mode follow the vertical alignment.
- Regional formats: dialogs, merge fields, printing, Find/Replace, copy and paste,
  undo, DBF import and the command line read and write numbers and dates correctly
  when the computer and the file differ; German formats for Austria and Luxembourg
  on macOS and Linux.
- **A number typed with the computer's decimal separator is stored as the file's:**
  `1,5` typed on a French or German computer in a file with English formats is
  1.5; it was read as 15. Numbers typed that way before keep
  their stored text and are now shown as they are read (15): check them.
- Dates typed in a drop-down calendar field, inserted or picked in a find request
  are read in the form shown (`03/04/2026` could become 4 March instead of 3
  April).
- Two open files no longer share Use System Formats; Preview and Table view follow
  the setting at once.
- Windows formats set by hand (day names, quoted text, unusual separators) are
  read safely; « System short date » follows the computer's order.
- Preview shows what the PDF prints: pictures in container fields, portal rows with
  pictures, checkbox sets and conditional formats. It no longer shows what a
  hidden group, portal or chart holds. Browse mode draws the borders of layout
  parts; PDFs print `<No Access>` and `<File Missing>` in the program's language.
- A hidden portal's rows, a hidden group's objects and a hidden chart no longer
  print or go into PDFs.
- Deleting every object of a layout no longer drops the unused object records
  FileMaker left in the file.
- JPEGs of no size or with an unsupported number of colours are left out of PDFs;
  a PNG's transparent colour prints transparent. A very long word in a wrapping
  text no longer stalls printing.
- Bold, italic and underline taken off an object stay off when it is copied and
  pasted as XML. Ticking the outer shadow keeps the inner one; a pasted
  `box-shadow: none` keeps the theme's hover shadow off.
- Dates, times and numbers follow the computer's regional format (they were always
  shown the French way): Windows' settings, the language and region on macOS and
  Linux, else the file's own format. It also decides how typed dates and decimals
  are read.
- Text starts at the top of a tall field, as in FileMaker; a click anywhere in a
  field enters it. Fields dragged from the Fields tab are tall enough for the
  theme's text.
- Layout mode: subscript, lowercase, title case and highlight work on fields and
  buttons too, and are copied with the object's style. An unticked shadow keeps
  its values in the file; editing one shadow value no longer changes the others,
  nor the other selected objects' whole shadow.
- Concealed fields print as bullets in PDFs and in Preview; their value was shown
  in clear.
- PDFs: long field values wrap; pictures in container fields print, other files
  show an icon and their name; portal rows print pictures, conditional formats,
  checkbox and radio sets; part borders print.
- The background a theme gives a header, footer or other part is drawn; it was
  lost when the theme also styles the texts inside that part (« Enlightened »:
  white text on white).
- Replace Field Contents from a portal's empty last row no longer empties the
  field in all related records.
- Two new records committed together are each checked with their own next serial
  number, so a unique serial can no longer be stored twice.
- A field set by its OnObjectModify script and then emptied empties the
  calculations that follow it. Revert Field no longer loses a value typed over a
  calculation.
- Importing into another file keeps rows whose required serial is empty when
  auto-enter is off.
- Portal filters read the layout's current record; the Data API's `portalData`
  follows the portal's filter and sort.
- Related summary fields total the related records in the Data API, Copy Record
  and GetLayoutObjectAttribute.
- A global field of another table occurrence is exported exactly once per record.
- Characters missing from a text's font are drawn in another installed font, on
  screen and in PDFs, instead of empty boxes; Japanese and Chinese text wraps
  between characters.
- Corner radii larger than the box are reduced instead of drawing a broken shape.
- Layout pictures are scaled to their object in their proportions (PDFs cropped
  them, the app stretched them).
- A conditional fill shows on objects whose style has a gradient; value lists
  stored without a definition are read; leftover object records are no longer
  drawn; several lines too tall for a field start at its top.
- Text pasted from FileMaker keeps the styles of its own parts, and the fonts it
  names are added to the file; the font of a wholly restyled text is copied.
- An object put back by Undo after a save is copied, undone and redone correctly.
- Format › Style, Size and Font fit only texts to their contents, and a group
  follows its texts.
- A label hidden with its group is no longer told to screen readers.
- **Records › Replace Field Contents**: with the cursor in a repetition, it
  overwrote the first repetition of every record; on a global field, it proposed
  an empty value.
- A summary field of related records, in a portal row or an export, gives the
  total of those records instead of the whole table's.
- Copy Record and `GetLayoutObjectAttribute` follow a portal's filter and sort.
- *Update matching*: a number match field that holds only a space matches nothing.
- **Save Records as Excel left out the fields placed in portals.** They are now
  columns, with a row per related record; two portals go side by side. The step
  is copied to and pasted from FileMaker with its file, options and
  calculations.
- CSV and tab exports write a line per related record, as FileMaker does, instead
  of joining the values in one cell.
- A styled part of a layout text no longer loses the object's other styles, and
  its bold, italic and underline are read as FileMaker writes them.
- A refused commit or import row uses up only the serial number that was refused;
  Tab uses up none. A number already taken in another file no longer blocks the
  commit for ever.
- The last visited value is no longer lost after a new record is refused and
  reverted.
- Import steps perform the auto-enter options of fields added after the step was
  set up, when the step has them on.
- **A value list that includes only related values was empty.** It now shows the
  values of the record: in drop-down lists, pop-up menus, checkbox and radio
  button sets, in List view, portal rows, Preview and PDF. It follows a match
  field just typed, before the record is committed. `ValueListItems`, « Member of
  value list » validation and sorts use it too; validation refused every value.
- **A field of the layout's own table in a portal row could show, and change, another
  record**: with two parent records matching the row, the first one's. It is now
  always the current record's, on screen, in calculations, Preview and PDF, and
  it shows in the portal's empty last row too, where typing in it creates no
  related record.
- Replace Field Contents on a related field changes every record related to the
  found set, from the menu and in scripts; it replaced nothing.
- With the cursor in a portal's empty last row, a script's Set Field creates a
  related record; it changed the first one.
- A script trigger's parameter sees the active portal row.
- A portal row's field whose related record does not exist, and may not be created,
  can be typed in; as in FileMaker, the text is dropped at the commit.
- Hide object when: `Self` is the field's value for related fields too.
- **A field of another table placed in a portal row was read, and written, in
  the wrong table**: typing in it silently changed the portal's own table's
  field with the same internal number. It is now read and edited in the record
  related to that row. Rows showing one related record no longer share an
  editor. Set Field with a portal row active, Copy Record,
  GetLayoutObjectAttribute and the Data API's `portalData` follow the row too.
- Find/Replace no longer takes a related field for
  one of the layout's table.
- A file inserted in external container storage could be lost when a deleted
  record had left a file with the same name.
- A commit of another file's records during a script's open transaction waits for
  its end, so that Revert Transaction undoes it.
- Auto-enter calculations and lookups that depend on each other are evaluated
  in order, on entry, duplication and import; a calculation waits until one of
  its fields has a value. When all the fields it reads become empty, a
  calculation that replaces the existing value empties its field, as in
  FileMaker (not with « always evaluate », nor when it does not replace).
  Lookups copy container fields.
- Duplicating a record evaluates on the copy the auto-enter calculations that
  replace the existing value (`Get ( UUID )` gives a new one); those set not to
  replace it keep the original's value, as in FileMaker.
- « Value from last visited record » takes the value of the record last opened for
  editing in this session (changed, or opened and committed), no longer the one
  displayed. Data goes before it, and a calculation applies only when there is
  no such record. The option is kept when a field is copied and pasted.
- Edit › Undo of a field already left updates the lookups and calculations that
  read it.
- Creation and modification name stamps use the user name.
- Values written by scripts, Replace, auto-enter and calculations take the type
  of their field (a date in a number field is its day number).
- In files with day/month dates or a decimal comma, script steps that read a
  field and write it back (custom dialogs, copy and paste, insert steps, Export
  Field Contents, Execute FileMaker Data API) no longer change dates and numbers.
- Script steps on repetition 2 or more read and write that repetition, and
  `Field[1]` in a repeating calculation is always the first one.
- A calculation that gives « ? » is stored as « ? » instead of leaving the old
  value; a `$$variable` set in a calculation field is kept.
- Unique, existing-value and range validation compare values, in the file's
  formats (`1200` and `01200` are the same number). So do the match fields of
  Import Records.
- Number fields keep their typed text in calculations and when imported from
  another FileMaker file. A Date field that holds no date is not valid
  (`IsValid`) and is 0 as a number.
- Replace Field Contents with serial numbers uses increments above 255.
- Find Matching Records finds the right records in non-US files, and text with
  operator characters. Sort Records by Field stays on the current record.
- Import Records with auto-enter gives new records their serial numbers
  generated on commit, over the value imported. Import Records and Insert File /
  Picture try every path of the list.
- Import Records: a field that is not imported uses up its column in folder and XML
  imports too, and each field's own auto-enter option is followed. Lookups that
  find a value and calculations that replace the existing value win over the
  value imported, also in records updated by *Update matching*; such a
  calculation whose fields are all empty empties the field.
- The Script Workspace lists the options of Replace Field Contents and Relookup
  Field Contents. « With dialog » of these two steps and of Revert Record is kept
  when steps are copied and pasted as XML.
- *Update matching*: a text match field is compared as its index does (accents as
  well as case ignored in French); a record matched by several rows is listed
  once in the found set. In an Excel source, empty cells at the end of a row
  empty their fields.
- `ExecuteSQL`: a « ? » stored in a number field reads `?`, and so does its `SUM`.
- Insert › Current Date, Current Time, Current User Name, From Index and From Last
  Visited Record: auto-enter calculations follow the inserted value; under the
  system's formats a date is inserted in the system's form.
- *Update matching*: a record that fails validation stays as it was, with error
  729; the other rows are imported.
- A pasted ODBC import step with the method *Update matching* is no longer kept as
  *Add*, nor copied back as *Replace*.
- A serial number generated on commit is given before validation: « Not empty » no
  longer refuses a new record.
- The import dialog's auto-enter check box answers a click on its caption.
- Preview shows portal rows. Preview and PDF use the portal's filter and sort,
  show the right related record, and replace merge fields for each row.
- PDF: objects past the printable width are cut at the right margin, as in Preview.
- Preview: a merge field on a summary in a sub-summary part shows the group's
  value, as print does.
- Preview and print: a summary field shows <No Access> when the account may not
  see the layout's records or the table. Its total was shown before.
- An object with a border on some sides only was drawn with a full box.
  Semi-transparent fills and borders were drawn opaque in PDFs. A rotated object
  with a shadow or a line width of its own was drawn unrotated.
- Underline, strikethrough, capitals, condensed or extended text and line
  spacing set on layout objects or in styles are drawn and printed.
- Save Changes to Theme on a FileMaker theme lost the deleted styles; they are
  now removed from the theme. Theme commands mark the file as changed.
- Copying, duplicating, cutting or deleting a popover button takes its popover
  along. In Find mode a click outside a popover closes it. A popover button
  placed beyond the layout's width is not shown in Browse and Find mode.
- Pasted layout objects and other pasted formulas with French function names
  are read as formulas.
- The Database Design Report lists every open file from any file's window.
- A script that only adds, deletes, resets, enables or disables accounts, or
  changes a password, was not saved without another edit, and its changes were
  lost by a later change in Manage Database or Manage Security. The new password
  given when a change is required at login was not written either.
- Add Account refuses an account the file cannot hold (the guest account's name, a
  name that is too long, no account number left); every later save failed.
  A script can no longer deactivate the account that is logged in (217).
- Importing from a FileMaker file reads only the records and fields that file's
  account may see, and is refused when it may not export.
- `basecraft-cli` and the MCP server show formulas, relationships, value list
  definitions and script steps only to accounts with the matching rights.
- A script trigger whose script shows a dialog or pauses holds its event until the
  script ends: answering No to « Save this record? » in OnRecordCommit keeps the
  record open, Yes saves it and goes on (next record, other layout, closing).
- A click on the layout background runs OnObjectValidate, OnObjectSave and
  OnObjectExit before the record is committed.
- A new or duplicated record left without typing is validated and runs
  OnRecordCommit like any other. A record left open in a window comes back when
  the window in front of it is closed.
- Layout mode: dragging many objects of a tab panel no longer freezes, and a group
  dragged and let go where it was stays selected.
- Layout mode: changing the font, size or style of a text object fits it to its
  styled parts and the names of its merge fields; centred text stays centred.
- Print and Print Setup steps with a landscape page stored by FileMaker are used in
  landscape; they were read as portrait.
- A segment added to a button bar is its last; resizing a bar resizes its
  segments; a duplicated bar keeps its own active segment.
- A popover too wide for either side of its button opens above it.
- Custom menus: closing a menu's editor with OK without a change no longer
  modifies the file; an account with limited menus can no longer run a greyed
  custom item by its shortcut.
- Layout mode: changing a layout text keeps the styles of its characters and
  paragraphs; they were lost at the first letter typed.
- Layout mode: objects copied from one file and pasted into another go to the
  fields, scripts, value lists, layouts, fonts and pictures of the same name
  there; they kept the first file's numbers and could point to something else.
  What the other file does not have is listed.
- A duplicated layout's script triggers work at once.
- Remote files: a container that fails to upload no longer creates its record again
  at each synchronisation; the file is sent again with the next change.
- Import Records from Excel reads the sheet stored in the script step, and the
  dialog has a menu of the sheets when there are several.
- Containers stored as a reference show their picture and can be exported; Export
  Field Contents without a stored file saves the container's file, not its name.
- Relationships, portals and the Sort Records step sorted by a value list, with a
  language or regrouped by a summary field now sort that way. OK in Edit
  Relationship no longer drops these options from the file.
- A sort by a related number or date field compares numbers and dates, in French
  files too; portals can be sorted by a related field.
- Manage Database: deleting a table keeps its occurrences and relationships unless
  « Also delete occurrences of these tables in the graph » is checked, as in
  FileMaker. They can then be pointed to another table.
- Manage Database: BaseCraft asks before a field becomes a calculation or a
  summary, or stops being a container, since its content is replaced or lost.
- Finds: `//` is today's date in comparisons and ranges; finds and Quick Find look
  in every repetition of a field.
- `Get ( SortState )` returns 2 when a sort field was changed after the sort and the
  records were not sorted again; it stays 1 while « Keep records in sorted order »
  is on, and when a record is created.
- `GetNextSerialValue`, `RelationInfo`, `LayoutObjectNames`, `FieldAnnotation` and
  `FieldDisplayNames` accept `Get ( FileName )`; the design functions on scripts,
  fields and layout objects answer for the file's own.
- Pasting layout objects whose popovers are nested very deeply no longer crashes;
  pasted objects with impossible positions are brought back within limits.
- Auto-complete in a date, time or timestamp drop-down list uses the system's form
  when the file uses system formats, so the right date is stored.
- Return in a pop-up menu whose value list got shorter while it was open no longer
  crashes.
- A field showing a formatted value, or the second field of its value list, runs
  OnObjectExit each time it is left.
- Send Mail: several recipients are separate addresses again, line breaks reach
  the message, and a mail too long to hand over is reported instead of lost.
- Sorting from the context menu on a related field sorts by that field.
- Table view: Edit and Format commands act on the cell being edited, and Ctrl+Z
  undoes typing in it.
- Set Variable with a calculation that cannot be evaluated stores « ? » and
  gives error 0.
- Damaged or crafted files whose contents expand beyond a limit when read are
  refused, with a message that says so; Recover keeps what fits.

## [0.1.2] - 2026-12-27

### Added

- Charts: gradients, legend on the left or right, rounded legend frame and its
  width, minor grid, text sizes and colours are read from the file and drawn.
  Chart Setup › Styles offers the gradients, legend sides, rounded frame and
  minor grid.
- Charts: the Y axis' minimum and maximum stored in the file are used, and
  gradients end in their second colour.
- Import Records: records can be imported into any table of the file, not only
  the layout's. Manage Database… opens from the target menu without losing the
  import.
- Import Records: the first record can be left out, and the target fields
  arranged by last order, name, type or custom order. Unicode (UTF-16,
  Macintosh) files are read.

### Changed

- Charts: bar widths, gaps and axis scale follow FileMaker's measured charts.
- Fields can hold up to 32,000 repetitions (255 before).
- A file that requires full access to be used by other files (the default for
  new files) is no longer used silently when another file shows its tables or
  value lists. BaseCraft asks each time the other file is opened, and needs an
  account with full access in both files. It never changes the list of
  authorized files.
- Import Records: a menu on each field chooses import, don't import or match.
  The character set is guessed from the file.
- Fields set to « Prohibit modification of value during data entry » behave as
  in FileMaker: typing or deleting shows « This operation could not be
  completed because the target field is not modifiable. », Paste and Cut do
  nothing, the Insert menu's commands are greyed (except From Index…),
  containers take no file, New Record can start in such a field, and the
  Insert… script steps give error 201. Set Field still writes them.

### Fixed

- Adding a value list to a file that had none, or a table without fields, left
  an undeclared entry in the file (0.1.0, 0.1.1): Claris's consistency check
  reports it as damaged (error 805). To put such a file right, change anything
  in Manage Database or Manage Value Lists and save it, or use File › Recover….
- New records now get the fixed value of a field's auto-enter option « Data ».
- Repetitions 128 to 255 of a field were stored in a form FileMaker does not
  use, and FileMaker's were not read (0.1.0, 0.1.1). Files from these versions
  are still read; each record is put right when BaseCraft next writes it.
- Import Records: the record being edited is saved before the import. Updating
  without a match field shows a message and keeps the dialog open. An .xls file
  is refused instead of being read as text.
- A file that asks for an account or an encryption password when it opens now
  also loads its externally stored containers, and the value lists it takes
  from other files.
- Charts: the colours of the major and minor grids were swapped.
- Charts with two or more Y series added in BaseCraft (0.1.0, 0.1.1) were
  written with a settings block unlike FileMaker's; they are put right when
  the chart is next edited.
- Charts with several series made from XML were read at the wrong places.
- A chart with settings BaseCraft does not understand is no longer edited at
  guessed places.

## [0.1.1] - 2026-12-26

### Security

- Layouts an account has no access to were listed and could be opened after
  its first change to a record was saved (0.1.0). They stay hidden.
- Damaged or hostile files (.fmp12, .xlsx, XML, .fmaddon, PDF, pictures, SVG
  icons, Snapshot Link) and extreme queries or finds: many cases that crashed
  the app, froze it or filled the memory now give an error or a partly
  readable file.

### Added

- Popovers point at their button.
- An open drop-down list has type-ahead and arrow, page, Home and End keys.
- LookupNext and « next lower / higher value » lookups follow
  FileMaker Pro 26's rule with several criteria.

### Changed

- Each table occurrence keeps its own found set, current record and sort in
  each window. Shown for the first time it has all records; new and
  duplicated records join the other found sets that show every record, and
  follow the current record in a sorted one.
- `Get ( RecordOpenState )` and `Get ( RecordOpenCount )` in transactions as
  FileMaker Pro 26.
- Go to Layout enters a layout the account cannot see and shows
  « <No Access> », as FileMaker Pro 26 does.
- The files of the data sources open hidden with the file that uses them:
  Window › Show Window opens their window, and each window shows the other's
  saved changes. A missing file gives an alert, a dialog to find it, and
  « <File Missing> » in its fields.
- Large files: lookups of the next lower or higher value, GetSummary, and
  merge fields and conditional formatting on a summary no longer read the
  whole table for each record; an open drop-down list draws only the rows in
  sight.

### Fixed

- Deleting a record also deletes the related records of another file when the
  relationship says so; they were left behind.
- A record being edited in one file's window can no longer be typed in from
  another file's window; the conflict used to show only at the commit.
- File › Print… in Find and Layout mode; View › Page Breaks also draws the
  horizontal lines.
- After a save or validation alert, the action that raised it (another
  record, mode, layout, window, a script) goes on, or not, as in FileMaker
  Pro 26. « Revert Field » puts back that field only, and Tab validates the
  field left. An open edit stays with its window.
- A field with « Prohibit modification of value during data entry » refuses
  typing; scripts still write it.
- Tab enters containers and selection-only fields and skips view-only,
  calculation and summary fields.
- Popovers open centred on their button and stay inside the window. The wheel
  scrolls only the portals that have a scroll bar.
- A script with full access privileges prints a layout the account cannot
  see.
- Revert Record brings back a portal row of another file.
- Merge fields, conditional formatting, hide conditions and calculation
  fields on a layout use the found set: a GetSummary field is no longer empty
  in Form and List views.
- Go to Related Record gives FileMaker Pro 26's results in every case
  compared.
- Finds: a wildcard next to punctuation matches punctuation (`a-*` finds
  `a--b`), and `*-22`, `*-*`, `06-@` and `==06-*` find what FileMaker Pro 26
  finds.

## [0.1.0] - 2026-12-25

First public version, covering the work from 2026-11-27 to 2026-12-25.
An early test version: work on copies of your files.
BaseCraft is an independent desktop database that opens and saves `.fmp12`
files; it is not affiliated with Claris.

Measured state (counts asserted by tests, see the linked pages):

- Calculation functions: 220 implemented, 16 partial, of 236
  ([COVERAGE.md](docs/COVERAGE.md)); 1,934 of 1,987 oracle expressions give
  FileMaker Pro 26's result.
- `Get()` flags: 135 implemented, 3 partial, of 138.
- Script steps: 162 implemented, 15 partial, 45 that return FileMaker's own
  desktop error by design (AI, server, plug-ins, iOS), of 222.
- Script triggers: 22 of 26. Layout object kinds: 15 full, 4 partial, of 19.
  Field control styles: 5 full, 2 partial, of 7. Error codes: 63 of 300 raised.
- Usable from the UI: 65 of 86 user capabilities (20 partial, 1 missing;
  [USABILITY.md](docs/USABILITY.md)).
- Windows compared with FileMaker Pro 26 and visually verified: 92 of 110
  ([VISUAL.md](docs/VISUAL.md)).

### Added

#### File and schema

- Read and write `.fmp12` files (HBAM7): tables, fields, field options,
  relationships, value lists, custom functions, scripts, layouts, themes,
  accounts and privilege sets. FileMaker Pro 26 opens the files written.
- Saves as FileMaker does: each commit or dialog OK is written to the open
  file in place, page by page (`in_place_saves=false` or the CLI's
  `--whole-file` writes a whole new file instead).
- Launch Center: create a blank file, convert CSV, tab text or Excel, open
  recent and favourite files.
- File › Manage › Database: tables, fields of every type, auto-enter,
  validation and storage options, calculation and summary fields,
  relationships list and graph (drag, resize, collapse, edit links).
- File › Manage: Value Lists (including lists from another file), Custom
  Functions, Security (accounts, privilege sets, extended privileges), Layouts,
  Themes, Custom Menus, Containers, External Data Sources (in part).
- Tables of another FileMaker file (File › Manage › External Data Sources,
  then Specify Table in the relationships graph): their fields and records show
  on layouts, in portals, calculations, finds and sorts, under the other file's
  own accounts and privileges. Copied formulas, the XML copy and the design
  report name their fields.
- Records of another file's table can be edited, created (from a portal's empty
  row too), duplicated, reverted and deleted one at a time, by hand or by
  script. The commit writes the other file, under its own privileges, field
  validation and auto-enter options; a file that is read-only, in use, open in
  another window or changed since it was read is left as it is, with an alert,
  and so are the other files of the same commit.
- Save a Copy As (copy, compacted, clone, self-contained, encrypted), Save a
  Copy as XML, Recover and consistency check.
- Encryption at rest: encrypted files open with their password and are saved
  encrypted; secure and open external container storage.
- Remote files: work on a file hosted by FileMaker Server through its Data
  API (File › Open Remote, `basecraft-cli`).

#### Layouts

- Layout mode: tool palette, Inspector, Objects pane, rulers and guides,
  arrange (group, align, distribute, order, lock, rotate), undo and redo.
- Object kinds: fields with every control style, text, shapes, pictures,
  portals, tab and slide controls, popovers, button bars, buttons, web
  viewers, charts.
- Charts drawn as the file describes, the same in Browse, Preview, PDF and
  Layout mode (there with sample data): background, legend position, frame
  and colours, major grid, X label angle, shaded and 3D styles, pie values and
  percentages, bubbles' own X, radius and label data. Chart Setup › Styles
  edits them and leaves every other byte as stored. A half-transparent
  colour stored in a file prints opaque. The size of bubbles saved by earlier
  BaseCraft versions shows as their radius data and moves there when edited.
- Parts and Part Setup, Layout Setup, New Layout/Report with the report
  assistant, label and envelope layouts, Set Tab Order on the layout.
- Conditional formatting, hide-object-when, merge fields, symbols and layout
  calculations, object and layout script triggers.
- Themes and styles: BaseCraft's own theme on new layouts; styles of existing
  files drawn; Save as New Style and theme management.

#### Browse/Find

- Browse mode in form, list and table views; several windows; status
  toolbar; right-click context menus.
- Records: new, duplicate, delete, commit, revert; portals with a creation
  row; Replace Field Contents; Find/Replace, Find Again; spelling; whole-record
  copy; styled text from the Format menu and the formatting bar.
- Find mode with requests, operators and omit; constrain, extend, modify last
  find; Quick Find; saved and recent finds; Sort Records; Show All / Omit /
  Show Omitted Only.
- Import records (tab, CSV, merge, Excel, XML, folders, FileMaker files;
  ODBC through a system DSN) and export records (text formats, Excel, XML).
- Import records into a new table: « New Table » in the import mapping's target
  menu makes a table named after the source, with a field per column. An import
  with a value past repetition 255, which a file cannot store, is refused.
- Clipboard exchange with FileMaker Pro on Windows (its clipboard formats).
- Web viewers in Browse mode (WebView2, WKWebView, WebKitGTK 4.1) with the
  `FileMaker.PerformScript` bridge.

#### Scripts

- Script Workspace: create, edit and delete scripts and steps with their
  options, script folders, copy and paste as FileMaker's XML.
- Script engine with call stack, variables, error capture, transactions and
  record locks; scripts run from menus, buttons and triggers.
- Script Debugger and Data Viewer.
- Custom menus and menu sets in Browse, Find and Preview modes.
- Add-ons: install, uninstall, create.

#### Calculations

- Calculation engine with FileMaker's syntax, stored and unstored
  calculations, dependency-ordered recalculation, repetitions, custom
  functions, ExecuteSQL (joins, subqueries, UNION, system tables), JSON,
  text, number, date/time, trigonometry, financial, container, design and
  `Get()` functions; formulas shown and typed in the active locale (French
  function names in the French interface).
- Locale handling: the file's own date, time and number formats; collation
  for the 54 index languages.

#### Output

- Preview mode with pagination: sub-summaries, grand summaries, footers,
  page breaks, sliding objects, page numbers.
- The Print Setup and Print script steps restore their stored paper and
  orientation.
- PDF output (File › Print, Save Records as PDF, script steps, CLI) with the
  installed TrueType fonts, or egui's bundled fonts as a fallback.
- Save Records as Excel, Snapshot Links, Send Mail, Database Design Report
  (HTML and XML).

#### Other

- `basecraft-cli`: JSON command line for scripts and AI agents (create files,
  edit the schema, read, find, sort and edit records, import, export, print to
  PDF), and an MCP server (`basecraft-cli mcp`).
- Web version (WebAssembly) at https://ripleyxlr8.github.io/basecraft/: files
  stay on the user's machine; Save downloads the file.
- French and English interfaces.

### Fixed

- Compared with FileMaker Pro 26 on 2026-12-25:
  - Go to Portal Row reaches a portal's creation row, and Set Field there creates a related record instead of writing over the last one. Set Field creates a missing related record. Revert Record brings back a deleted portal row. Revert Transaction keeps the script's found set. Duplicate Record on a portal row copies the related record.
  - FileMaker no longer crashes in Save a Copy as XML on a file in which BaseCraft created a layout, and its Recover no longer reports a problem in such layouts. For a file made before this fix, run FileMaker's Recover.
  - Value lists made in BaseCraft keep their name and source in FileMaker. Sorts and finds stored in scripts work there.
  - Finds and the word index split words as FileMaker does (`06-01`, `12:30` and `7/8` are one word; `1.5` and `l'eau` are one in English, two in French), and punctuation typed in a criterion must be in the text.
  - Go to Related Record on the layout's own table keeps the found set; without « Show only related records », a record outside the found set shows all records.
  - The consistency check no longer reports sound FileMaker files as damaged.
- Finds, sorts, summaries, calculations, value lists and ExecuteSQL no longer use values the account may not see, as observed in FileMaker Pro 26.
- Deleting a record whose related records the account may not delete is refused (200) and deletes nothing. A record the account may not view can no longer be edited, opened or duplicated.
- « Records via this layout » is enforced and can be set in Manage Security: check it in limited privilege sets made with earlier versions, whose layouts may show « <No Access> » until it is set.
- Import leaves out the fields the account may not modify; Save Records as Excel leaves out hidden records.
- A crash in the middle of a save no longer leaves a file half written: the next opening in BaseCraft gives the state before or after that save. A `.basecraft-journal` file stands next to the database while it is being written.
- Accounts and privileges are enforced on every path that changes or gives out data: deletions, imports, Replace, Relookup, exports, PDF, Table view, value lists, Data API step, `basecraft-cli`, Layout mode, Script Workspace and Save a Copy as XML. Read-only accounts can write global fields.
- Large files: List, Table, Form and Preview, finds and sorts on related fields, update imports, exports with summaries and deletions no longer read the whole table again for each record. Summary fields show their value on layouts.
- Entry: typing after Tab or New Record no longer goes into another record in List view and portals; shortcuts end the field first; sorting keeps the current record; portals with a scroll bar scroll; Omit Multiple refuses a number too large. Portal lines are validated, committed and reverted with their record. Revert Record removes a new record.
- Reverting a record whose OnRecordRevert script deletes it no longer writes its values over the next record. A deletion the account may not do leaves the record open.
- Scripts started from a portal row read, change and delete that row's record, also with filtered or sorted portals and two portals on the same table occurrence.
- LookupNext, GetField with a repetition, GetRecordIDsFromFoundSet on related records, and several calculation error codes.
- Damaged files give an error or open instead of crashing or freezing BaseCraft.
- A save that fails (full disk, locked file) leaves the original file as it was, in the app and in `basecraft-cli`. Changes another program made to an open file are not written over. Save a Copy, New, Recover and exports no longer replace an open database. `basecraft-cli recover` without `-o` does not write over an earlier recovered file.
- Scripts: Delete Record, Delete All Records and Delete Portal Row delete the related records the relationships say, and give 200 without the privilege. Another layout and back keeps the found set, sort and current record. A reverted transaction gives each window its found set back. Revert Record no longer undoes what an earlier script or the user had committed.
- Set Field on a related record keeps the parent record open; both are validated, committed or reverted together.
- Go to Related Record reads « Show only related records » from the right option bit. A script made in BaseCraft before this fix with that box ticked now reads as « Use external table's layouts »: tick the box again.
Fixes found by the user-journey tests (USABILITY.md, QA 2026-12-15) and
issue #1, among others:

- Edit Relationship, Sort Records and Portal Setup showed only three fields
  of their lists.
- Popovers: the buttons inside them were drawn in the theme's default
  button style (white box, grey border, dark text) because a layout's own
  named styles stored as a long value (`[L].[33]`) were not read; they are
  now read, and saved back the same way. A popover whose « Show title bar »
  is cleared (option bit 2, matched with FileMaker Pro 26) no longer shows
  a « Popover » title bar over its first button; the bar follows that
  option, not whether a title exists, in Browse mode and in the setup
  panels.
- A button with an icon and a plain text label (no label calculation)
  showed its icon without its label in Browse mode.
- Buttons kept their normal look under the pointer unless their own
  style had a hover rule; they now take the hover and pressed looks of
  their theme and named style too (the buttons inside a popover).
- A narrow button's one-word label was cut between two letters (« Id »
  drawn « I »); it now runs into the padding when it fits inside the
  border.
- File › Save did not add a new file to Recent.
- An unstored calculation over related fields (such as `Count (
  Related::id )`) with « do not evaluate if all referenced fields are
  empty » showed no value: the related fields were read from no
  occurrence instead of the calculation's own.
- A line break typed inside quotes in a calculation (stored by FileMaker
  as a private character) now evaluates as FileMaker compiles it, a
  space, so ExecuteSQL queries written over several lines work.
- « Unsaved changes » showed after only moving between layouts when a
  layout's script cleared an already empty field: an empty value is no
  change.
- Dynamic menus: globals in layout calculations, buttons in portal rows and
  popovers. Go to Layout by name or number calculation read its
  calculation where FileMaker stores it, so menus whose buttons go to a
  layout named by a script parameter now work; a popover closes when its
  layout is left.
- Layout objects are stacked as FileMaker stacks them (the object list's
  stacking order), not in the order their records are stored: a button bar
  or other buttons in front of a background rectangle were drawn behind it,
  so side menus showed as an empty strip. Arrange's order is saved the same
  way.
- Objects inside a group or another container are stacked by the
  container's contents list, as FileMaker does: buttons and fields placed on
  a panel's background rectangle (a list's column-heading buttons, a form
  panel's fields) were drawn behind it and could not be clicked.
- A portal on the layout's own table occurrence (a master-detail list)
  shows the whole found set instead of only the current record, and a click
  on one of its rows makes that record the current one.
- Button icons written with the full SVG path syntax (relative commands,
  H / V, S, Q / T, arcs, numbers run together), group transforms and
  polygons are drawn; such icons (most imported ones) showed nothing.
- Scripts whose steps without parameters carry no step number (older files)
  no longer stop Save a Copy as XML, the command line's script runner and
  script copying; custom functions over 1000 bytes no longer read as empty.
- QA round 2: validation message, find with the file's locale, the Text tool,
  Part Definition boxes, New Record putting the typing into the new record's
  first field, among 11 bugs fixed.
- A record is committed by a click on the layout background; the Format menu
  keeps the selection.
- Large files: opening and saving read only what they need (a one-record
  save on a 36 MB file from 13 s to 0.6 s); in-place commits no longer
  corrupt index pages written in a non-shortest form; rewrites are refused
  when a table's leaf chain misses sectors.
- Screen readers: the controls of the Inspector and of Layout mode's toolbars,
  and the colours and boxes of the « Color » dialog, have names.
- Print's blank record printed nothing on a layout of another file's table.

### Known limitations

- No sharing or hosting: File › Sharing is greyed; FileMaker Server is
  reached only through the Data API (Remote files). A separate project,
  basecraft-server, is at an early stage.
- Printing hands BaseCraft's PDF to the OS viewer; printer and copies are
  chosen there. Page setup is not saved in the file and has no scale.
- No AI or model functions (GetEmbedding, GetTokenCount, ComputeModel,
  PredictFromModel, GetRAGSpaceInfo, …) and no AI script steps: they return
  FileMaker's own "not available" error. No iOS-only features (Live Text).
- Plug-ins: installation is recorded, but no native plug-in code is loaded.
- 21 of 86 user capabilities are partial or missing, among them External Data
  Sources (no import, replace or delete-all on another file's table; ODBC
  sources not saved), container Transfer Data, parts of Custom Menus, themes and text
  formatting in Layout mode (see [GAPS.md](docs/GAPS.md)).
- Encryption: encrypting a plain file from the app and AES-128 files are not
  supported. External-server and OAuth accounts cannot log in; "Run script
  with full access privileges" is not honoured.
- CryptEncrypt / CryptDecrypt use their own byte layout, not readable by
  FileMaker.
- Linux: web viewers need WebKitGTK 4.1 and an X11 or XWayland window; under
  Wayland they show a placeholder. The clipboard exchanges text only on Linux,
  macOS and the web.
- The builds are not code-signed.

[Unreleased]: https://github.com/ripleyXLR8/basecraft/compare/v0.1.7...main
[0.1.7]: https://github.com/ripleyXLR8/basecraft/compare/v0.1.6...v0.1.7
[0.1.6]: https://github.com/ripleyXLR8/basecraft/compare/v0.1.5...v0.1.6
[0.1.5]: https://github.com/ripleyXLR8/basecraft/compare/v0.1.4...v0.1.5
[0.1.4]: https://github.com/ripleyXLR8/basecraft/compare/v0.1.3...v0.1.4
[0.1.3]: https://github.com/ripleyXLR8/basecraft/compare/v0.1.2...v0.1.3
[0.1.2]: https://github.com/ripleyXLR8/basecraft/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/ripleyXLR8/basecraft/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/ripleyXLR8/basecraft/releases/tag/v0.1.0
