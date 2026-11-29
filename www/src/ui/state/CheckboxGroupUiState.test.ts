import { describe, expect, it } from "vitest"
import { CheckboxGroupUiState } from "./CheckboxGroupUiState.ts"

describe(CheckboxGroupUiState.createList, () => {
    it("properly parses collection to checkbox groups", () => {
        const checkboxGroups = CheckboxGroupUiState.createList([
            {
                one: "one1",
                two: "two_",
                three: "three_",
                four: "four1",
                five: "five1",
            },
            {
                four: "four2",
                one: "one2",
                five: "five2",
            },
        ])

        console.log(checkboxGroups)
        expect(checkboxGroups).toHaveLength(5)
        expect(checkboxGroups.filter(group => group.checkboxSelections.has(undefined))).toHaveLength(2)
    })
})