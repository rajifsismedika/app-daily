/** Look of a field component. `filter` stands above a list, `plain` leaves the look to the caller's class. */
export interface FieldLook {
    variant?: 'field' | 'filter' | 'plain';
    /** `sm` fits inside a table row. */
    size?: 'md' | 'sm';
}

export function fieldClass({ variant = 'field', size = 'md' }: FieldLook): string {
    if (variant === 'plain') return '';
    return ['ui-field', variant === 'filter' ? 'ui-filter' : 'ui-field-full', size === 'sm' ? 'ui-field-sm' : '']
        .filter(Boolean)
        .join(' ');
}
