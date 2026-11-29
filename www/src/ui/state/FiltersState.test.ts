import { describe, expect, it } from "vitest"
import { FiltersState } from "./FiltersState.ts"
import { DEBIAN_SOURCES_COLLECTION } from "../../aptRepositoryService/testData/debian.ts"
import { NVIDIA_FLAT_REPO } from "../../aptRepositoryService/testData/nvdia.ts"

describe(FiltersState, () => {
    it("properly parses collection to checkbox groups", () => {
        const filtersState = new FiltersState([
            DEBIAN_SOURCES_COLLECTION.collection,
            ...NVIDIA_FLAT_REPO.collections,
        ])

        console.log(filtersState.collectionFilters)
        expect(new Set(filtersState.collectionFilters.map(x => x.groupName)))
            .toEqual(new Set(['arch', 'suite', 'component']))
    })
})
