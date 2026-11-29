import type { CheckboxGroupUiState } from "../../state/CheckboxGroupUiState.ts"
import type { StateAndSetter } from "../../state/StateAndSetter.ts"
import "./CheckboxGroup.css"

export function CheckboxGroup({
    state: { groupName, checkboxSelections },
    setState,
}: StateAndSetter<CheckboxGroupUiState>) {
    return (
        <fieldset className="checkbox-group">
            <legend>{groupName}</legend>
            {checkboxSelections.entries().map(([optionName, isChecked]) => (
                <label key={optionName}>
                    <input
                        name={optionName}
                        type="checkbox"
                        checked={isChecked}
                        onChange={(ev) =>
                            setState((state) => state.withSelection(optionName, ev.target.checked))
                        }
                    />
                    <span>{optionName === undefined ? '[undefined]' : optionName}</span>
                </label>
            ))}
        </fieldset>
    )
}
