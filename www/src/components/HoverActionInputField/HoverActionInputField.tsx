import { type DetailedHTMLProps, type InputHTMLAttributes, type ReactNode } from "react"
import "./HoverActionInputField.css"

interface HoverActionInputFieldProps extends DetailedHTMLProps<InputHTMLAttributes<HTMLInputElement>, HTMLInputElement> {
    children: ReactNode
}

export function HoverActionInputField({
    children,
    ...inputFieldProps
}: HoverActionInputFieldProps) {
    return <div className='container'>
        <input {...inputFieldProps} className='input-field' />
        <div className='action-container'>
            {children}
        </div>
    </div>
}
