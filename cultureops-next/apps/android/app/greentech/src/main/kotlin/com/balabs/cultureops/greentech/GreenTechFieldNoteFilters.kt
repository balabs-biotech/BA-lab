package com.balabs.cultureops.greentech

internal fun filterGreenTechFieldNotes(
    notes: List<GreenTechFieldNote>,
    category: String = "all",
    origin: String = "all",
): List<GreenTechFieldNote> = notes.filter { note ->
    (category == "all" || note.category == category) &&
        (origin == "all" || note.inputMethod == origin)
}
