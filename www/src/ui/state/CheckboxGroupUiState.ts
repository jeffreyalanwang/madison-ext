export class CheckboxGroupUiState {
    readonly groupName: string
    readonly checkboxSelections: ReadonlyMap<string | undefined, boolean> // preserves insertion order

    constructor(groupName: string, keys: Array<string | undefined>, defaultAll: boolean = true) {
        this.groupName = groupName
        this.checkboxSelections = new Map(keys.map((key) => [key, defaultAll] as const))
    }

    /**
     * Used to determine the checkbox key (i.e. name/label)
     * from a record entry's value.
     *
     * @param value
     * @private
     */
    private static toStringIfDefined(value: any): string | undefined {
        if (value === undefined) return undefined
        return String(value)
    }
    static createList(objs: Record<string, any>[], defaultAll: boolean = true): CheckboxGroupUiState[] {
        let groupNames: readonly string[] = [] // maintains order
        const checkboxKeys = new Map<string, Set<string | undefined>>() // Set preserves insertion order of property values

        for (const obj of objs) {
            groupNames = orderedMerge(groupNames, Object.keys(obj))

            const untouchedGroups = new Map(checkboxKeys)
            Object.entries(obj).forEach(([propertyName, propertyValue]) => {
                const groupName = propertyName
                const checkboxKey = CheckboxGroupUiState.toStringIfDefined(propertyValue)

                if (checkboxKeys.has(groupName)) {
                    untouchedGroups.delete(groupName)
                } else {
                    checkboxKeys.set(propertyName, new Set())
                }
                checkboxKeys.get(propertyName)!.add(checkboxKey)
            })
            untouchedGroups.forEach(set => set.add(undefined))
        }

        // filter out groups with only one value (e.g. undefined)
        checkboxKeys.forEach((value, key) => {
            if (value.size === 1) {
                checkboxKeys.delete(key)
                groupNames = groupNames.filter((name) => name !== key)
            }
        })

        return groupNames.map(
            (key) => new CheckboxGroupUiState(key, Array.from(checkboxKeys.get(key)!), defaultAll),
        )
    }

    /**
     * @param obj Must have been built with {@link CheckboxGroupUiState.createList}.
     */
    matches(obj: Record<string, any>): boolean {
        const propertyValue = obj[this.groupName]
        const checkboxKey = CheckboxGroupUiState.toStringIfDefined(propertyValue)
        return this.checkboxSelections.get(checkboxKey) ?? false
    }

    withSelection(checkboxKey: string | undefined, newValue: boolean): CheckboxGroupUiState {
        const checkboxSelections = new Map(this.checkboxSelections)
        checkboxSelections.set(checkboxKey, newValue)
        return {
            __proto__: CheckboxGroupUiState.prototype,
            ...this,
            checkboxSelections
        }
    }
}

function orderedMerge<T>(a: readonly T[], b: readonly T[]): T[] {
    const out = new Set<T>()

    let aIndex = 0
    let bIndex = 0
    while (aIndex < a.length && bIndex < b.length) {
        const aItem = a[aIndex]
        if (out.has(aItem)) {
            aIndex++
            continue
        }
        const bItem = b[bIndex]
        if (out.has(bItem)) {
            bIndex++
            continue
        }

        if (aItem === bItem) {
            out.add(aItem)
            aIndex++
            bIndex++
            continue
        }
        if (b.includes(aItem, bIndex + 1)) {
            out.add(aItem)
            aIndex++
            continue
        }
        if (a.includes(bItem, aIndex + 1)) {
            out.add(bItem)
            bIndex++
            continue
        }
        out.add(aItem)
        aIndex++
    }
    for (; aIndex < a.length; aIndex++) {
        out.add(a[aIndex])
    }
    for (; bIndex < b.length; bIndex++) {
        out.add(b[bIndex])
    }

    return Array.from(out)
}
