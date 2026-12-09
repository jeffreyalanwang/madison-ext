import type { MultiSelectState } from "../../state/MultiSelectState.ts"
import type { StateAndSetter } from "../../state/StateAndSetter.ts"
import "./CheckboxGroup.css"

interface CheckboxGroupProps extends StateAndSetter<MultiSelectState> {
    groupName: string
}

export function CheckboxGroup({
    groupName,
    state: { map },
    setState,
}: CheckboxGroupProps) {
    return (
        <fieldset className="checkbox-group">
            <legend>{groupName}</legend>
            {map.entries().toArray().map(([optionName, isChecked]) => (
                <label key={optionName}>
                    <input
                        name={optionName}
                        type="checkbox"
                        checked={isChecked}
                        onChange={(ev) =>
                            setState((state) => state.with(optionName, ev.target.checked))
                        }
                    />
                    <span>{optionName === undefined ? '[undefined]' : optionName}</span>
                </label>
            ))}
        </fieldset>
    )
}
